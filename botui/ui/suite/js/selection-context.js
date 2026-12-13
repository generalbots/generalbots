"use strict";
/*
 * #3464/#3465 — one selection contract for the whole suite.
 *
 * An app publishes what is selected with `GBSelection.set({ app, id, type,
 * title })`. The shell then owns the direct-manipulation affordances (context
 * menu item, keyboard shortcut, long press, floating pill) and the handoff to
 * Chat. Chat reads the same object, so no app has to know how Chat is opened.
 *
 * The contract is deliberately small and plain: four strings, all normalized
 * and length-capped. Nothing here writes markup from the payload (callers use
 * `textContent`), nothing auto-sends a chat message, and the handoff opens a
 * window instead of navigating, so an app keeps its unsaved state.
 */
(function (window, document) {
  if (!window || !document) return;
  if (window.GBSelection) return;

  var STORAGE_KEY = "gb-selection:active";
  var EVENT = "gb:selection";
  var PILL_ID = "gb-selection-pill";
  var LIMITS = { app: 48, id: 200, type: 48, title: 200 };
  var active = read();

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function text(value, max) {
    if (value == null) return "";
    var out = String(value)
      .replace(/[\u0000-\u001F\u007F]+/g, " ")
      .replace(/\s+/g, " ")
      .trim();
    if (max && out.length > max) out = out.slice(0, max - 1).trim() + "\u2026";
    return out;
  }

  function normalize(raw) {
    if (!raw || typeof raw !== "object") return null;
    var app = text(raw.app, LIMITS.app).toLowerCase() || "desktop";
    var type = text(raw.type, LIMITS.type) || "item";
    var title = text(raw.title, LIMITS.title);
    var id = text(raw.id, LIMITS.id);
    if (!title && !id) return null;
    if (!title) title = id;
    if (!id) id = app + ":" + type + ":" + title;
    return { app: app, id: id, type: type, title: title };
  }

  function same(a, b) {
    return !!a && !!b && a.app === b.app && a.id === b.id &&
      a.type === b.type && a.title === b.title;
  }

  function storage() {
    try { return window.sessionStorage; } catch (e) { return null; }
  }

  function read() {
    var store = storage();
    if (!store) return null;
    try {
      var raw = store.getItem(STORAGE_KEY);
      return raw ? normalize(JSON.parse(raw)) : null;
    } catch (e) {
      return null;
    }
  }

  function write(value) {
    var store = storage();
    if (!store) return;
    try {
      if (value) store.setItem(STORAGE_KEY, JSON.stringify(value));
      else store.removeItem(STORAGE_KEY);
    } catch (e) {
      if (window.gbLogError) window.gbLogError(e, "GBSelection.write");
    }
  }

  function appLabel(app) {
    var id = String(app || "");
    var registry = window.APPS_REGISTRY || (window.__GBWindowManager && window.__GBWindowManager.APPS_REGISTRY);
    var entry = null;
    if (Array.isArray(registry)) {
      entry = registry.filter(function (candidate) { return candidate && candidate.id === id; })[0] || null;
    }
    if (entry) {
      if (typeof window.gbAppTitle === "function") return window.gbAppTitle(entry);
      return entry.title || entry.id;
    }
    return id ? id.charAt(0).toUpperCase() + id.slice(1) : "";
  }

  function typeLabel(type) {
    var raw = text(type, LIMITS.type) || "item";
    return t("selection-type-" + raw, raw);
  }

  function describe(selection) {
    var sel = normalize(selection);
    if (!sel) return "";
    return t("selection-context-label", "{app} \u00b7 {type} \u00b7 {title}", {
      app: appLabel(sel.app),
      type: typeLabel(sel.type),
      title: sel.title
    });
  }

  /* The literal line Chat puts above the draft. Kept here so every surface
     that hands a selection over produces exactly the same string. */
  function prefillLine(selection) {
    var sel = normalize(selection);
    if (!sel) return "";
    return t("selection-prefill-line", "[Context: {app} \u00b7 {type} \u00b7 {title} \u00b7 #{id}]", {
      app: appLabel(sel.app),
      type: typeLabel(sel.type),
      title: sel.title,
      id: sel.id
    });
  }

  /* Replace the line Chat inserted last time instead of stacking contexts.
     The rest of the draft is returned byte-for-byte. */
  function replacePrefill(draft, previousLine, nextLine) {
    var value = typeof draft === "string" ? draft : "";
    var line = typeof nextLine === "string" ? nextLine : "";
    if (!line) return value;
    if (value.indexOf(line) !== -1) return value;
    if (previousLine) {
      var at = value.indexOf(previousLine);
      if (at !== -1) {
        return value.slice(0, at) + line + value.slice(at + previousLine.length);
      }
    }
    return value ? line + "\n" + value : line + "\n";
  }

  function clearPrefill(draft, line) {
    var value = typeof draft === "string" ? draft : "";
    if (!line) return value;
    var out = value;
    var at = out.indexOf(line);
    while (at !== -1) {
      var end = at + line.length;
      if (out.charAt(end) === "\n") end += 1;
      out = out.slice(0, at) + out.slice(end);
      at = out.indexOf(line);
    }
    return out;
  }

  function emit(selection) {
    if (typeof window.CustomEvent !== "function" || !document.dispatchEvent) return;
    try {
      document.dispatchEvent(new window.CustomEvent(EVENT, {
        detail: selection,
        bubbles: false
      }));
    } catch (e) {
      if (window.gbLogError) window.gbLogError(e, "GBSelection.emit");
    }
  }

  function appOf(element) {
    var node = element;
    while (node && node.getAttribute) {
      var app = node.getAttribute("data-gb-app");
      if (app) return app;
      node = node.parentElement || null;
    }
    return "";
  }

  function fromElement(element) {
    if (!element || typeof element.closest !== "function") return null;
    var node = element.closest("[data-gb-sel-id], [data-gb-sel-title], [data-entity-id], [data-entity-type]");
    if (!node) {
      node = element.closest('tr[data-id], li[data-id], [role="row"][data-id], article[data-id]');
    }
    if (!node) return null;
    var app = node.getAttribute("data-gb-sel-app") || appOf(node) || "desktop";
    var id = node.getAttribute("data-gb-sel-id") || node.getAttribute("data-entity-id") ||
      node.getAttribute("data-id") || "";
    var type = node.getAttribute("data-gb-sel-type") || node.getAttribute("data-entity-type") ||
      node.getAttribute("data-type") || "item";
    var title = node.getAttribute("data-gb-sel-title") || node.getAttribute("data-name") ||
      node.getAttribute("data-title") || "";
    if (!title) {
      var row = node.querySelector ? node.querySelector(".title, .name, h1, h2, h3, h4, strong, td") : null;
      title = row && row.textContent ? row.textContent : node.textContent;
    }
    return normalize({ app: app, id: id, type: type, title: title });
  }

  function inputSelection() {
    var field = document.activeElement;
    if (!field) return null;
    var tag = String(field.tagName || "").toUpperCase();
    if (tag !== "INPUT" && tag !== "TEXTAREA") return null;
    var start = field.selectionStart;
    var end = field.selectionEnd;
    if (typeof start !== "number" || typeof end !== "number" || end <= start) return null;
    return { text: String(field.value || "").substring(start, end), app: appOf(field) || "desktop" };
  }

  function fromTextSelection(element) {
    var picked = "";
    var app = appOf(element || document.activeElement) || "desktop";
    var range = inputSelection();
    if (range) {
      picked = range.text;
      app = range.app || app;
    } else {
      try {
        var selection = window.getSelection && window.getSelection();
        picked = selection ? String(selection).trim() : "";
        if (picked && selection.anchorNode) {
          var host = selection.anchorNode.parentElement || selection.anchorNode;
          app = appOf(host) || app;
        }
      } catch (e) {
        picked = "";
      }
    }
    picked = text(picked, LIMITS.title);
    if (!picked) return null;
    var stamp = picked.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 60);
    return normalize({
      app: app,
      id: app + ":text:" + (stamp || "selection"),
      type: "text",
      title: picked
    });
  }

  function renderPill(selection) {
    if (!document.body) return;
    var pill = document.getElementById(PILL_ID);
    if (!selection) {
      if (pill && pill.parentNode) pill.parentNode.removeChild(pill);
      return;
    }
    if (!pill) {
      pill = document.createElement("div");
      pill.id = PILL_ID;
      pill.className = "gb-selection-pill";
      pill.setAttribute("data-gb-selection-pill", "");
      var label = document.createElement("span");
      label.className = "gb-selection-pill-label";
      label.setAttribute("role", "status");
      label.setAttribute("aria-live", "polite");
      var ask = document.createElement("button");
      ask.type = "button";
      ask.className = "gb-selection-pill-ask";
      var dismiss = document.createElement("button");
      dismiss.type = "button";
      dismiss.className = "gb-selection-pill-dismiss";
      pill.appendChild(label);
      pill.appendChild(ask);
      pill.appendChild(dismiss);
      ask.addEventListener("click", function () {
        handoff(get());
      });
      dismiss.addEventListener("click", function () {
        clear();
        renderPill(null);
      });
      document.body.appendChild(pill);
    }
    var textNode = pill.querySelector(".gb-selection-pill-label");
    var askBtn = pill.querySelector(".gb-selection-pill-ask");
    var dismissBtn = pill.querySelector(".gb-selection-pill-dismiss");
    var label = t("selection-pill-label", "Selected: {title}", { title: selection.title });
    if (textNode) textNode.textContent = label;
    if (askBtn) {
      askBtn.textContent = t("selection-pill-ask", "Ask Chat");
      askBtn.setAttribute("title", label);
    }
    if (dismissBtn) {
      dismissBtn.textContent = "\u00d7";
      var dismissLabel = t("selection-pill-dismiss", "Dismiss selection");
      dismissBtn.setAttribute("aria-label", dismissLabel);
      dismissBtn.setAttribute("title", dismissLabel);
    }
  }

  function set(raw, opts) {
    var next = normalize(raw);
    if (!next) return null;
    var changed = !same(active, next);
    active = next;
    write(active);
    if (!opts || opts.pill !== false) renderPill(active);
    if (changed || (opts && opts.force)) emit(active);
    return active;
  }

  function get() {
    return active ? { app: active.app, id: active.id, type: active.type, title: active.title } : null;
  }

  function snapshot() {
    return get();
  }

  function clear(opts) {
    var had = !!active;
    active = null;
    write(null);
    renderPill(null);
    if (had || (opts && opts.force)) emit(null);
    return null;
  }

  function openChat() {
    var present = document.getElementById("chat-app") !== null;
    var manager = window.WindowManager;
    if (present) {
      var chat = manager && Array.isArray(manager.openWindows)
        ? manager.openWindows.filter(function (win) { return win && win.id === "chat"; })[0]
        : null;
      if (chat && chat.isMinimized && typeof manager.toggleMinimize === "function") {
        manager.toggleMinimize("chat");
      } else if (manager && typeof manager.focus === "function") {
        manager.focus("chat");
      }
      return true;
    }
    if (manager && typeof manager.openDeepLink === "function") {
      manager.openDeepLink("chat", {});
      return true;
    }
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink("chat", {});
      return true;
    }
    return false;
  }

  /* Hand the selection to Chat. Never sends the message for the person and
     never navigates away from the app that owns the unsaved work. */
  function handoff(raw) {
    var sel = set(raw, { pill: false });
    if (!sel) return null;
    var opened = openChat();
    renderPill(null);
    emit(sel);
    if (typeof window.GBToasts === "object" && window.GBToasts && typeof window.GBToasts.info === "function") {
      window.GBToasts.info(opened
        ? t("selection-opened-chat", "Selection added to Chat. Nothing was sent to the bot.")
        : t("selection-unavailable", "Open Chat to use this selection."));
    }
    return sel;
  }

  function dismissPill() {
    if (document.getElementById(PILL_ID)) renderPill(null);
  }

  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape") dismissPill();
  });

  window.GBSelection = {
    normalize: normalize,
    describe: describe,
    prefillLine: prefillLine,
    replacePrefill: replacePrefill,
    clearPrefill: clearPrefill,
    fromElement: fromElement,
    fromTextSelection: fromTextSelection,
    set: set,
    get: get,
    snapshot: snapshot,
    clear: clear,
    handoff: handoff,
    openChat: openChat,
    dismissPill: dismissPill
  };
})(window, document);
