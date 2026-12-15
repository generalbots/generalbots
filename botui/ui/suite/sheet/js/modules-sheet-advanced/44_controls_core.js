"use strict";

// Enterprise controls (#3197).
//
// The workspace used to keep every rule in `localStorage`: "protect this range"
// only greyed out toolbar buttons, the server never saw the policy and another
// author could overwrite the range. The policy now lives in the workbook JSON
// and is enforced by the sheet handlers; this module mirrors the server object
// so the existing tab modules keep working, and pushes every change to
// `/api/sheet/policy`.
//
// Only the fields the server owns are sent (classification, watermark,
// external sharing, audit retention, protection, range access). A range-access
// rule is enforced on writes: the server derives the caller's share role
// (owner/editor/viewer) and refuses a cell the rule hides from it (#3303), so
// the rule travels in the same payload as the other server-owned rules.
// Hiding a range from *reading* is not enforced — the grid still loads the
// whole worksheet — and the tab says so; input ranges and the external-link
// allowlist also stay browser previews and are marked as such. The snapshot
// (#3198) is signed and verified by the server and arrives in the same view,
// so the cache mirrors it like any other server-owned rule.

(function () {
  var dialogSeq = 0;
  var cache = null;
  var provenance = {
    loaded: false,
    canEdit: false,
    enforcement: "server",
    updatedAt: null,
    updatedBy: null,
    history: [],
    errorCode: "",
  };

  function t(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    if (window.i18n && window.i18n.tOr) return window.i18n.tOr(key, fallback, params);
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    return fallback;
  }

  function sheetId() {
    try {
      if (window.SheetCore && typeof window.SheetCore.currentSheetId === "function") {
        var id = window.SheetCore.currentSheetId();
        if (id) return String(id);
      }
    } catch (error) {
      return "current";
    }
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) {
      return String(window.__LOADED_SHEET.id);
    }
    return "current";
  }

  // Identity of the policy document. It is no longer a storage key: the workbook
  // JSON is the source of truth and the server is asked on every open.
  function storageKey() {
    return "gb-sheet-controls:" + sheetId();
  }

  function defaultAllowances() {
    return {
      selectLocked: true,
      selectUnlocked: true,
      format: false,
      insertDeleteRows: false,
      sort: false,
      filter: false,
      usePivot: false,
    };
  }

  function emptyState() {
    return {
      version: 1,
      localOnly: false,
      enforcedByServer: true,
      classification: { level: "internal", exportPolicy: "allow" },
      watermark: { required: false, text: "" },
      externalShare: "allow",
      internalDomains: [],
      protection: {
        scope: "sheet",
        target: "",
        locked: false,
        hash: "",
        allowances: defaultAllowances(),
      },
      audit: { retentionDays: 365, onExport: false, entries: [] },
      updatedAt: null,
      updatedBy: null,
      history: [],
      inputs: [],
      acl: [],
      links: { allowlist: [], current: [] },
      snapshot: null,
    };
  }

  // Range-access rules as the server returns them: `rangeAccess` on the wire,
  // `{range, readable, hidden}` in the tab. Anything that is not a rule with a
  // range is dropped, so a damaged document cannot blank the list silently.
  function normalizeRules(rules) {
    var out = [];
    rules.forEach(function (rule) {
      if (!rule || typeof rule !== "object") return;
      var range = String(rule.range || "").trim().toUpperCase();
      if (!range) return;
      out.push({
        range: range,
        readable: Array.isArray(rule.readable) ? rule.readable.map(String) : [],
        hidden: Array.isArray(rule.hidden) ? rule.hidden.map(String) : [],
      });
    });
    return out;
  }

  function normalize(parsed) {
    var base = emptyState();
    if (!parsed || typeof parsed !== "object") return base;
    if (parsed.protection && typeof parsed.protection === "object") {
      base.protection.scope = parsed.protection.scope || base.protection.scope;
      base.protection.target = parsed.protection.target || "";
      base.protection.locked = Boolean(parsed.protection.locked);
      base.protection.hash = parsed.protection.hash || parsed.protection.passwordHash || "";
      var allowed = parsed.protection.allowances;
      if (allowed && typeof allowed === "object") {
        Object.keys(base.protection.allowances).forEach(function (key) {
          if (typeof allowed[key] === "boolean") base.protection.allowances[key] = allowed[key];
        });
      }
    }
    if (parsed.classification && typeof parsed.classification === "object") {
      base.classification.level = parsed.classification.level || base.classification.level;
      base.classification.exportPolicy =
        parsed.classification.exportPolicy || base.classification.exportPolicy;
    }
    if (parsed.watermark && typeof parsed.watermark === "object") {
      base.watermark.required = Boolean(parsed.watermark.required);
      base.watermark.text = String(parsed.watermark.text || "");
    }
    if (parsed.externalShare === "allow" || parsed.externalShare === "deny") {
      base.externalShare = parsed.externalShare;
    }
    if (Array.isArray(parsed.internalDomains)) base.internalDomains = parsed.internalDomains.slice();
    if (Array.isArray(parsed.inputs)) base.inputs = parsed.inputs;
    if (Array.isArray(parsed.rangeAccess)) base.acl = normalizeRules(parsed.rangeAccess);
    else if (Array.isArray(parsed.acl)) base.acl = normalizeRules(parsed.acl);
    if (parsed.links && typeof parsed.links === "object") {
      if (Array.isArray(parsed.links.allowlist)) base.links.allowlist = parsed.links.allowlist;
      if (Array.isArray(parsed.links.current)) base.links.current = parsed.links.current;
    }
    if (parsed.audit && typeof parsed.audit === "object") {
      var days = Number(parsed.audit.retentionDays);
      if (Number.isFinite(days) && days > 0) base.audit.retentionDays = days;
      base.audit.onExport = Boolean(parsed.audit.onExport);
      if (Array.isArray(parsed.audit.entries)) base.audit.entries = parsed.audit.entries;
    }
    base.updatedAt = parsed.updatedAt || null;
    base.updatedBy = parsed.updatedBy || null;
    if (Array.isArray(parsed.history)) base.history = parsed.history;
    if (parsed.snapshot && typeof parsed.snapshot === "object") base.snapshot = parsed.snapshot;
    return base;
  }

  // The server subset: exactly what a handler reads. The audit trail and the
  // provenance are server-owned, so they are never sent back.
  function wire(state) {
    var source = state || emptyState();
    return {
      version: 1,
      classification: {
        level: source.classification.level,
        exportPolicy: source.classification.exportPolicy,
      },
      watermark: {
        required: Boolean(source.watermark.required),
        text: String(source.watermark.text || ""),
      },
      externalShare: source.externalShare === "deny" ? "deny" : "allow",
      internalDomains: Array.isArray(source.internalDomains) ? source.internalDomains : [],
      audit: {
        retentionDays: Number(source.audit.retentionDays) || 365,
        onExport: Boolean(source.audit.onExport),
      },
      protection: {
        scope: source.protection.scope,
        target: source.protection.target,
        locked: Boolean(source.protection.locked),
        passwordHash: source.protection.hash || null,
        allowances: source.protection.allowances,
      },
      rangeAccess: normalizeRules(Array.isArray(source.acl) ? source.acl : []),
    };
  }

  function state() {
    return cache ? normalize(cache) : emptyState();
  }

  function syncAudience(next) {
    if (!window.GBCollab || typeof window.GBCollab.setAudience !== "function") return;
    var level = next && next.classification ? next.classification.level : null;
    window.GBCollab.setAudience({ classification: level });
  }

  function save(next) {
    cache = normalize(next);
    syncAudience(cache);
    push(cache);
    return true;
  }

  function mutate(fn) {
    var current = state();
    var result = fn(current);
    save(current);
    return result;
  }

  function push(next) {
    if (!window.SheetControlsApi || typeof window.SheetControlsApi.savePolicy !== "function") {
      return Promise.resolve({ ok: false, offline: true });
    }
    return window.SheetControlsApi.savePolicy(sheetId(), wire(next)).then(function (result) {
      if (result && result.ok && result.body && result.body.policy) {
        apply(result.body);
      } else if (result) {
        provenance.errorCode = result.code || "";
      }
      return result;
    });
  }

  function apply(view) {
    if (!view || typeof view !== "object") return state();
    cache = normalize(view.policy || view);
    syncAudience(cache);
    provenance.loaded = true;
    provenance.canEdit = Boolean(view.canEdit);
    provenance.enforcement = view.enforcement || "server";
    provenance.updatedAt = view.updatedAt || null;
    provenance.updatedBy = view.updatedBy || null;
    provenance.history = Array.isArray(view.history) ? view.history : [];
    provenance.errorCode = "";
    return state();
  }

  function load() {
    if (!window.SheetControlsApi || typeof window.SheetControlsApi.loadPolicy !== "function") {
      return Promise.resolve(state());
    }
    return window.SheetControlsApi.loadPolicy(sheetId()).then(function (result) {
      if (result && result.ok) return apply(result.body);
      provenance.errorCode = (result && result.code) || (result && result.offline ? "offline" : "");
      return state();
    });
  }

  // The form is usable until the server answers; after a load only the owner
  // may change the policy (the server refuses everyone else with a code).
  function canEdit() {
    return !provenance.loaded || provenance.canEdit;
  }

  function reset() {
    cache = null;
    provenance = {
      loaded: false,
      canEdit: false,
      enforcement: "server",
      updatedAt: null,
      updatedBy: null,
      history: [],
      errorCode: "",
    };
  }

  function hash(value) {
    var text = String(value == null ? "" : value);
    var h = 2166136261;
    for (var i = 0; i < text.length; i++) {
      h ^= text.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return (h >>> 0).toString(16).padStart(8, "0");
  }

  function element(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = String(text);
    return node;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function focusables(root) {
    if (!root || typeof root.querySelectorAll !== "function") return [];
    return Array.prototype.slice.call(root.querySelectorAll(
      'button:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])',
    ));
  }

  function setStatus(dialog, message, isError) {
    var region = dialog && dialog.querySelector(".ss-ctrl-status");
    if (!region) return;
    region.textContent = message;
    if (region.classList) region.classList.toggle("ss-ctrl-status-error", Boolean(isError));
  }

  function makeDialog(titleKey, titleFallback) {
    var restore = document.activeElement;
    var dialog = element("div", "ss-ctrl-dialog");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    var titleId = "ss-ctrl-title-" + (++dialogSeq);
    dialog.setAttribute("aria-labelledby", titleId);
    dialog.tabIndex = -1;

    var header = element("div", "ss-ctrl-header");
    var heading = element("h2", "", t(titleKey, titleFallback));
    heading.id = titleId;
    heading.setAttribute("data-i18n", titleKey);
    var close = element("button", "ss-ctrl-close", "\u00d7");
    close.type = "button";
    close.setAttribute("aria-label", t("sheet-ctrl-close", "Close"));
    close.setAttribute("data-i18n-aria-label", "sheet-ctrl-close");
    header.appendChild(heading);
    header.appendChild(close);

    var note = element("p", "ss-ctrl-server-note", t("sheet-ctrl-server-note",
      "Stored with the workbook and enforced by the server on every write, share and export."));
    note.setAttribute("data-i18n", "sheet-ctrl-server-note");

    var tabs = element("div", "ss-ctrl-tabs");
    tabs.setAttribute("role", "tablist");
    var status = element("p", "ss-ctrl-status", t("sheet-ctrl-status-ready", "Ready."));
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("data-i18n", "sheet-ctrl-status-ready");
    var body = element("div", "ss-ctrl-body");
    dialog.appendChild(header);
    dialog.appendChild(note);
    dialog.appendChild(tabs);
    dialog.appendChild(status);
    dialog.appendChild(body);

    function onKey(event) {
      if (event.key === "Escape") {
        event.preventDefault();
        api.close();
        return;
      }
      if (event.key !== "Tab") return;
      var items = focusables(dialog);
      if (!items.length) return;
      var first = items[0];
      var last = items[items.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }

    function onDown(event) {
      if (dialog.contains && !dialog.contains(event.target)) api.close();
    }

    var api = {
      root: dialog,
      tabs: tabs,
      body: body,
      status: status,
      close: function () {
        if (dialog.isConnected === false) return;
        document.removeEventListener("keydown", onKey, true);
        document.removeEventListener("pointerdown", onDown, true);
        if (dialog.remove) dialog.remove();
        if (restore && restore.isConnected !== false && typeof restore.focus === "function") {
          restore.focus();
        }
      },
      setStatus: function (message, isError) { setStatus(dialog, message, isError); },
    };
    close.addEventListener("click", api.close);
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onDown, true);
    var host = document.getElementById("sheet-modal-container") || document.body;
    if (host && host.appendChild) host.appendChild(dialog);
    return api;
  }

  function flash(message) {
    if (window.sheetNotify) window.sheetNotify(message, false);
  }

  var api = {
    t: t,
    sheetId: sheetId,
    storageKey: storageKey,
    emptyState: emptyState,
    state: state,
    save: save,
    mutate: mutate,
    load: load,
    apply: apply,
    wire: wire,
    reset: reset,
    provenance: function () { return provenance; },
    canEdit: canEdit,
    hash: hash,
    element: element,
    escapeHtml: escapeHtml,
    focusables: focusables,
    setStatus: setStatus,
    makeDialog: makeDialog,
    flash: flash,
  };
  window.SheetControls = api;
})();
