/* #4159 — one anchor, one menu, one ghost preview for every editable field.
   Thin adapter over GB.ai.transform; exclusions come from the catalog. */
(function (window, document) {
  "use strict";

  var MARK = "data-gb-field-wizard";
  var ANCHOR = "gb-field-wizard-anchor";
  var MENU = "gb-field-wizard-menu";
  var ICON = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M12 3v4M12 17v4M3 12h4M17 12h4M5.6 5.6l2.8 2.8M15.6 15.6l2.8 2.8M18.4 5.6l-2.8 2.8M8.4 15.6l-2.8 2.8"/><circle cx="12" cy="12" r="2.5"/></svg>';
  var state = {
    field: null, anchor: null, menu: null, scope: null,
    preview: null, initialized: false, booted: false, sequence: 0,
  };
  var anchors = typeof WeakMap === "function" ? new WeakMap() : null;

  function rememberAnchor(field, anchor) {
    if (!field || !anchor) return;
    if (anchors) anchors.set(field, anchor);
    else field.__gbFieldWizardAnchor = anchor;
  }

  function anchorFor(field) {
    if (!field) return null;
    if (anchors) return anchors.get(field) || null;
    return field.__gbFieldWizardAnchor || null;
  }

  function t(key, fallback, params) {
    var text = "";
    try {
      text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    text = text && text !== key ? text : fallback;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function make(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function setAttr(node, name, value) {
    if (node && node.setAttribute) node.setAttribute(name, String(value));
    return node;
  }

  function fieldValue(field) {
    if (!field) return "";
    if (typeof field.value === "string") return field.value;
    return String(field.textContent || "");
  }

  function fieldScope(field) {
    var tools = window.GBAiTools;
    var start = field && typeof field.selectionStart === "number" ? field.selectionStart : 0;
    var end = field && typeof field.selectionEnd === "number" ? field.selectionEnd : start;
    var value = fieldValue(field);
    var info = null;
    if (tools && typeof tools.scope === "function") {
      try { info = tools.scope(value, start, end); } catch (error) { info = null; }
    }
    if (!info || !info.counts) {
      var kind = end > start ? "selection" : "field";
      info = {
        kind: kind,
        start: kind === "selection" ? start : 0,
        end: kind === "selection" ? end : value.length,
        text: kind === "selection" ? value.slice(start, end) : value,
        counts: { selection: Math.max(0, end - start), field: value.length },
      };
    }
    return info;
  }

  function ai() { return window.GB && window.GB.ai; }

  function eligible(field) {
    var bus = ai();
    if (!bus || !field || !field.tagName) return false;
    if (bus.isExcluded(field)) return false;
    return bus.actionsFor(field).length > 0;
  }

  function fieldId(field) {
    if (!field) return "";
    return String(field.id || field.name || field.getAttribute("data-gb-field-id") || "field-" + state.sequence);
  }

  function decorate(field) {
    if (!field || !eligible(field) || field.getAttribute(MARK) === "1") return null;
    setAttr(field, MARK, "1");
    if (!field.id && !field.name && !field.getAttribute("data-gb-field-id")) setAttr(field, "data-gb-field-id", "gb-field-" + (state.sequence += 1));
    var anchor = make("button", ANCHOR);
    setAttr(anchor, "type", "button");
    setAttr(anchor, "aria-haspopup", "menu");
    setAttr(anchor, "aria-expanded", "false");
    setAttr(anchor, "aria-label", t("field-wizard-a11y-open", "Open field actions"));
    setAttr(anchor, "tabindex", "0");
    anchor.innerHTML = ICON;
    rememberAnchor(field, anchor);
    anchor.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      if (event && event.stopPropagation) event.stopPropagation();
      activate(field, anchor);
    });
    anchor.addEventListener("keydown", function (event) {
      if (event && (event.key === "Enter" || event.key === " ")) {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        activate(field, anchor);
      }
    });
    if (field.parentNode) {
      if (field.parentNode.classList) field.parentNode.classList.add("gb-field-wizard-host");
      field.parentNode.appendChild(anchor);
    }
    return anchor;
  }

  function positionMenu(menu, field) {
    if (!field || typeof field.getBoundingClientRect !== "function") return;
    try {
      var rect = field.getBoundingClientRect();
      menu.style.position = "fixed";
      var width = menu.offsetWidth || 320;
      var available = (window.innerWidth || document.documentElement.clientWidth || 1024);
      var left = Math.min(Math.max(4, rect.left), Math.max(4, available - width - 4));
      menu.style.left = left + "px";
      menu.style.top = (rect.bottom + 2) + "px";
    } catch (error) { /* harness fields have no layout */ }
  }

  function mountFallback(field, anchor) {
    if (state.menu) close(false);
    state.field = field;
    state.anchor = anchor || anchorFor(field) || state.anchor;
    var fallback = make("div", MENU);
    setAttr(fallback, "id", "gb-field-wizard-menu-" + (state.sequence += 1));
    setAttr(fallback, "role", "menu");
    setAttr(fallback, "aria-label", t("field-wizard-menu-label", "Field actions"));
    fallback.appendChild(make("div", "gb-field-wizard-empty", t("field-wizard-status-semantics", "Not available for this field")));
    (document.body || document.documentElement).appendChild(fallback);
    state.menu = fallback;
    positionMenu(fallback, field);
    if (state.anchor) {
      setAttr(state.anchor, "aria-expanded", "true");
      if (state.anchor.focus) state.anchor.focus();
    }
    return fallback;
  }

  function activate(field, anchor) {
    if (state.menu && state.field === field) {
      close(true);
      return;
    }
    if (state.menu) close(false);
    var target = anchor || anchorFor(field) || state.anchor;
    state.anchor = target;
    try {
      if (!open(field, target)) mountFallback(field, target);
    } catch (error) {
      /* Never leave a click or keyboard activation looking dead: mount the
         shell menu even if an optional adapter (footer/scope/ranking) fails. */
      mountFallback(field, target);
    }
  }

  function mount(root) {
    var scope = root || document;
    var selector = 'input[type="text"],input[type="search"],input[type="url"],input[type="email"],input[type="tel"],input[type="number"],textarea,[contenteditable=""],[contenteditable="true"]';
    var fields = scope.querySelectorAll ? scope.querySelectorAll(selector) : [];
    var count = 0;
    for (var i = 0; i < fields.length; i += 1) if (decorate(fields[i])) count += 1;
    return count;
  }

  function close(returnFocus) {
    if (state.menu && state.menu.parentNode) state.menu.parentNode.removeChild(state.menu);
    if (state.anchor) setAttr(state.anchor, "aria-expanded", "false");
    state.menu = null;
    if (returnFocus !== false && state.field && state.field.focus) state.field.focus();
  }

  function rankActions(actions, field, semantic) {
    var tools = window.GBAiTools;
    if (!tools || typeof tools.ranked !== "function") return actions;
    var ctx = {
      app: (field && field.getAttribute && field.getAttribute("data-gb-app")) || "suite",
      semantics: semantic,
      locale: (field && field.lang) || "en",
    };
    var ids = actions.map(function (action) { return action.id; });
    var ordered = tools.ranked(ids, ctx);
    return ordered.map(function (id) {
      for (var i = 0; i < actions.length; i += 1) if (actions[i].id === id) return actions[i];
      return null;
    }).filter(Boolean);
  }

  function addAction(grid, field, action, custom) {
    var button = make("button", "gb-field-wizard-action", t(action.key, action.label));
    setAttr(button, "type", "button");
    setAttr(button, "role", "menuitem");
    setAttr(button, "data-gb-wizard-action", action.id);
    var policy = ai().resolvePolicy(field);
    if (policy.scope === "local-only" && !ai().localSupports(action.id, ai().semanticsOf(field))) {
      button.disabled = true;
      setAttr(button, "aria-disabled", "true");
      setAttr(button, "title", t("field-wizard-status-policy", "Policy blocks cloud"));
    }
    button.addEventListener("click", function () { execute(action, field, custom); });
    grid.appendChild(button);
    return button;
  }

  function execute(action, field, custom) {
    var params = {};
    var filter = state.menu && state.menu.querySelector ? state.menu.querySelector(".gb-field-wizard-filter") : null;
    if (action.id === "custom") {
      var instruction = filter && filter.value ? String(filter.value).replace(/^\/custom\s*/i, "").trim() : "";
      if (!instruction) {
        if (filter && filter.focus) { filter.value = "/custom "; filter.focus(); }
        return Promise.resolve({ status: "blocked", reason: "instruction" });
      }
      params.instruction = instruction;
    }
    if (action.id === "translate") return renderTranslate(field);
    return run(action.id, { params: params });
  }

  function renderTranslate(field) {
    var grid = state.menu ? state.menu.querySelector(".gb-field-wizard-grid") : null;
    if (!grid) return [];
    grid.textContent = "";
    var tools = window.GBAiTools;
    var locales = tools && tools.LOCALES ? tools.LOCALES : ["en", "pt-BR"];
    locales.forEach(function (locale) {
      var button = make("button", "gb-field-wizard-action", locale);
      setAttr(button, "type", "button");
      setAttr(button, "role", "menuitem");
      button.addEventListener("click", function () { run("translate", { params: { target: locale } }); });
      grid.appendChild(button);
    });
    return locales;
  }

  function addScopeRow(menu, field, scope) {
    if (scope.counts.selection <= 0 || scope.counts.selection >= scope.counts.field) return;
    var row = make("div", "gb-field-wizard-scope");
    setAttr(row, "role", "group");
    setAttr(row, "aria-label", t("field-wizard-scope", "Scope"));
    ["selection", "field"].forEach(function (kind) {
      var label = kind === "selection" ? t("field-wizard-scope-selection", "Selection") : t("field-wizard-scope-field", "Whole field");
      var button = make("button", "gb-field-wizard-scope-btn", label + " · " + t("field-wizard-scope-count", "{count} characters", { count: scope.counts[kind] }));
      setAttr(button, "type", "button");
      setAttr(button, "data-gb-scope", kind);
      setAttr(button, "aria-pressed", scope.kind === kind ? "true" : "false");
      button.addEventListener("click", function () {
        state.scope = kind === "selection"
          ? { kind: "selection", start: scope.start, end: scope.end, text: fieldValue(field).slice(scope.start, scope.end), counts: scope.counts }
          : { kind: "field", start: 0, end: fieldValue(field).length, text: fieldValue(field), counts: scope.counts };
        menu.querySelectorAll(".gb-field-wizard-scope-btn").forEach(function (node) {
          setAttr(node, "aria-pressed", node.getAttribute("data-gb-scope") === kind ? "true" : "false");
        });
      });
      row.appendChild(button);
    });
    menu.appendChild(row);
  }

  function open(field, anchor) {
    if (!eligible(field)) return null;
    close(false);
    state.field = field;
    var target = anchor || anchorFor(field);
    if (target) state.anchor = target;
    state.scope = fieldScope(field);
    var menu = make("div", MENU);
    setAttr(menu, "role", "menu");
    setAttr(menu, "aria-label", t("field-wizard-menu-label", "Field actions"));
    setAttr(menu, "id", "gb-field-wizard-menu-" + (state.sequence += 1));
    /* Mount before populating so a failure in one optional section cannot
       leave the click with no visible menu at all. */
    (document.body || document.documentElement).appendChild(menu);
    state.menu = menu;
    if (state.anchor) setAttr(state.anchor, "aria-expanded", "true");
    try {
      addScopeRow(menu, field, state.scope);
    } catch (error) { /* scope row is optional */ }
    var filter = make("input", "gb-field-wizard-filter");
    setAttr(filter, "type", "search");
    setAttr(filter, "placeholder", t("field-wizard-filter", "Filter actions"));
    setAttr(filter, "aria-label", t("field-wizard-filter", "Filter actions"));
    var grid = make("div", "gb-field-wizard-grid");
    setAttr(grid, "role", "presentation");
    var semantic = ai().semanticsOf(field);
    var actions = rankActions(ai().actionsFor(field), field, semantic);
    var showAll = actions.length <= 12;
    function render() {
      grid.textContent = "";
      actions.slice(0, showAll ? actions.length : 12).forEach(function (action) { addAction(grid, field, action); });
      if (!showAll) {
        var more = make("button", "gb-field-wizard-action", t("field-wizard-action-more", "More…"));
        setAttr(more, "type", "button");
        more.addEventListener("click", function () { showAll = true; render(); });
        grid.appendChild(more);
      }
      if (!actions.length) grid.appendChild(make("div", "gb-field-wizard-empty", t("field-wizard-status-semantics", "Not available for this field")));
    }
    render();
    filter.addEventListener("input", function () {
      var tools = window.GBAiTools;
      var filtered = tools && tools.filterActions ? tools.filterActions(filter.value, actions) : actions;
      actions = filtered;
      render();
    });
    menu.appendChild(filter);
    menu.appendChild(grid);
    var footer = make("div", "gb-field-wizard-footer", ai().footer({ policy: ai().resolvePolicy(field).scope, model: "model" }));
    setAttr(footer, "aria-live", "polite");
    menu.appendChild(footer);
    menu.addEventListener("keydown", function (event) {
      if (event.key === "Escape") { if (event.preventDefault) event.preventDefault(); close(true); return; }
      if (event.key === "Tab") {
        if (event.preventDefault) event.preventDefault();
        var selection = state.scope && state.scope.kind === "selection";
        state.scope = selection
          ? { kind: "field", start: 0, end: fieldValue(field).length, text: fieldValue(field), counts: state.scope.counts }
          : fieldScope(field);
      }
      if (!/^Arrow/.test(event.key)) return;
      if (event.preventDefault) event.preventDefault();
      var buttons = menu.querySelectorAll ? menu.querySelectorAll(".gb-field-wizard-action") : [];
      if (!buttons.length) return;
      var at = 0;
      for (var i = 0; i < buttons.length; i += 1) if (buttons[i] === document.activeElement) at = i;
      var next = event.key === "ArrowLeft" ? at - 1 : event.key === "ArrowRight" ? at + 1 : event.key === "ArrowUp" ? at - 3 : at + 3;
      next = Math.max(0, Math.min(buttons.length - 1, next));
      if (buttons[next] && buttons[next].focus) buttons[next].focus();
    });
    if (state.menu && menu.parentNode === null) {
      (document.body || document.documentElement).appendChild(menu);
    }
    positionMenu(menu, field);
    if (state.anchor) setAttr(state.anchor, "aria-expanded", "true");
    if (filter && filter.focus) filter.focus();
    return menu;
  }

  function applyText(field, scope, text) {
    return window.GBFieldEditor.applyText(field, scope, text);
  }

  function bindPreview(p) {
    p.onKey = function (event) {
      if (event.key === "Enter") { if (event.preventDefault) event.preventDefault(); acceptPreview(); }
      else if (event.key === "Escape" || (event.key && event.key.length === 1)) cancelPreview(false);
    };
    if (p.field.addEventListener) p.field.addEventListener("keydown", p.onKey);
  }

  function focusPreviewField(field, scope) {
    if (!field || !field.focus) return;
    try { field.focus(); } catch (error) { return; }
    if (!scope || scope.kind !== "selection") return;
    if (typeof field.setSelectionRange === "function") {
      try { field.setSelectionRange(scope.start, scope.end); } catch (error) { /* keep native caret */ }
    } else if (window.GBFieldEditor && window.GBFieldEditor.selectionAt) {
      window.GBFieldEditor.selectionAt(field, scope.start, scope.end);
    }
  }

  /* Preview is a dimmed overlay, never a dialog; only accept records provenance. */
  function preview(field, scope, result, action) {
    cancelPreview(false);
    focusPreviewField(field, scope);
    var overlay = make("div", "gb-field-wizard-ghost", result.text);
    setAttr(overlay, "role", "status");
    setAttr(overlay, "aria-live", "polite");
    setAttr(overlay, "aria-label", t("field-wizard-preview-label", "Preview of the suggested text"));
    var hint = make("div", "gb-field-wizard-ghost-hint", t("field-wizard-preview-hint", "Enter to accept · Esc to revert"));
    overlay.appendChild(hint);
    if (field && field.parentNode) field.parentNode.appendChild(overlay);
    state.preview = { field: field, scope: scope, result: result, action: action, beforeValue: fieldValue(field), overlay: overlay };
    bindPreview(state.preview);
    return state.preview;
  }

  function acceptPreview(options) {
    var pending = state.preview;
    if (!pending) return { ok: false, reason: "missing" };
    if (fieldValue(pending.field) !== pending.beforeValue) {
      cancelPreview(false);
      return { ok: false, reason: "stale" };
    }
    var applied = applyText(pending.field, pending.scope, pending.result.text);
    var bus = ai();
    var provenance = bus && bus.provenance;
    var row = provenance && provenance.record ? provenance.record({
      accepted: true,
      fieldId: fieldId(pending.field),
      app: (pending.field && pending.field.getAttribute && pending.field.getAttribute("data-gb-app")) || "suite",
      semantics: bus.semanticsOf(pending.field),
      action: pending.action && pending.action.id ? pending.action.id : String(pending.action || ""),
      model: pending.result.model,
      provider: pending.result.provider,
      before: applied.before,
      after: applied.after,
      contentLogging: options && options.contentLogging === true,
    }) : null;
    setAttr(pending.field, "data-gb-ai-applied", pending.result.model || "local");
    setAttr(pending.field, "title", t("field-wizard-provenance", "AI-edited · {model} · {time}", {
      model: pending.result.model || "local",
      time: new Date().toISOString().slice(11, 16),
    }));
    if (window.GBAiTools && window.GBAiTools.record) {
      window.GBAiTools.record(pending.action && pending.action.id ? pending.action.id : String(pending.action || ""), {
        app: (pending.field && pending.field.getAttribute && pending.field.getAttribute("data-gb-app")) || "suite",
        semantics: bus.semanticsOf(pending.field),
        locale: pending.field.lang || "en",
      });
    }
    cancelPreview(false);
    try {
      if (window.CustomEvent) window.dispatchEvent(new window.CustomEvent("gb:field-wizard-applied", { detail: { field: fieldId(pending.field), action: pending.action } }));
    } catch (error) { /* no event bus */ }
    return { ok: true, applied: applied, provenance: row };
  }

  function cancelPreview(announce) {
    var p = state.preview;
    if (!p) return false;
    if (p.onKey && p.field && p.field.removeEventListener) p.field.removeEventListener("keydown", p.onKey);
    if (p.overlay && p.overlay.parentNode) p.overlay.parentNode.removeChild(p.overlay);
    state.preview = null;
    if (announce && document.getElementById("aria-live")) document.getElementById("aria-live").textContent = t("field-wizard-status-cancelled", "Cancelled");
    return true;
  }

  function run(action, options) {
    var opts = options || {};
    var bus = ai();
    if (!bus || !state.field) return Promise.resolve({ status: "error", code: "no-field" });
    var field = state.field;
    var scope = state.scope || fieldScope(field);
    var transform = opts.transform || bus.transform;
    return Promise.resolve(transform({
      text: fieldValue(field),
      action: action,
      scope: scope,
      params: opts.params || {},
      field: {
        element: field,
        app: (field.getAttribute && field.getAttribute("data-gb-app")) || "suite",
        semantics: bus.semanticsOf(field),
      },
      locale: field.lang || "en",
      signal: opts.signal,
      onDelta: opts.onDelta,
    })).then(function (result) {
      if (!result || result.status !== "ok") {
        var footer = state.menu && state.menu.querySelector && state.menu.querySelector(".gb-field-wizard-footer");
        if (footer) footer.textContent = result && (result.statusText || result.message || (result.reasonKey ? t(result.reasonKey, result.reason) : "")) || t("field-wizard-status-server", "The transform failed");
        return result;
      }
      close(false);
      preview(field, scope, result, action);
      return result;
    });
  }

  function boot() {
    if (state.booted) return;
    state.booted = true;
    mount(document);
    if (window.GBFieldWizardAdapters) window.GBFieldWizardAdapters.init();
    if (window.MutationObserver && document.body) {
      var scheduled = false;
      new window.MutationObserver(function () {
        if (scheduled) return;
        scheduled = true;
        window.setTimeout(function () { scheduled = false; mount(document); }, 50);
      }).observe(document.body, { childList: true, subtree: true });
    }
  }

  function init() {
    if (state.initialized) return;
    state.initialized = true;
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", boot, { once: true });
    } else {
      boot();
    }
    document.addEventListener("keydown", function (event) {
      if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key === "Enter") {
        var field = event.target;
        if (!eligible(field)) return;
        if (event.preventDefault) event.preventDefault();
        open(field);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key === "Enter" && eligible(event.target)) {
        if (event.target.getAttribute && event.target.getAttribute("data-gb-slash") === "off") return;
        var tools = window.GBAiTools;
        var parsed = tools && tools.parseSlash ? tools.parseSlash(fieldValue(event.target), { selectionStart: event.target.selectionStart || 0 }) : null;
        if (!parsed) return;
        if (event.preventDefault) event.preventDefault();
        state.field = event.target;
        state.scope = fieldScope(event.target);
        run(parsed.action, { params: parsed.params });
      }
    });
    document.addEventListener("htmx:afterSwap", function () { mount(document); });
    document.addEventListener("gb:locale", function () { mount(document); });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && state.menu) {
        if (event.preventDefault) event.preventDefault();
        close(true);
      }
    });
    document.addEventListener("click", function (event) {
      if (!state.menu || !event.target) return;
      if (state.menu.contains && state.menu.contains(event.target)) return;
      if (state.anchor && (state.anchor === event.target || (state.anchor.contains && state.anchor.contains(event.target)))) return;
      close(false);
    });
  }

  function setField(field) {
    state.field = field || null;
    state.scope = field ? fieldScope(field) : null;
    return state.scope;
  }
  var API = {
    MARK: MARK,
    isEligible: eligible,
    mount: mount,
    open: open,
    close: close,
    run: run,
    setField: setField,
    preview: preview,
    acceptPreview: acceptPreview,
    cancelPreview: cancelPreview,
    applyText: applyText,
    fieldScope: fieldScope,
    init: init,
  };
  window.GBFieldWizard = API;
  window.GB = window.GB || {};
  window.GB.fieldWizard = API;
  if (document && document.addEventListener) init();
})(window, document);
