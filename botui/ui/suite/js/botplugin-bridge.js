"use strict";
/*
 * #4799 — shared BotPlugin presence handshake and one-time install suggestion
 * for Docs/Sheets/Slides clipboard shortcuts. Reads only the harmless DOM
 * marker / same-origin GB_BOTPLUGIN_READY handshake; never touches clipboard
 * data, document text or credentials, and never cancels native key events.
 */
(function (win, doc) {
  "use strict";
  if (!win || !doc || win.GBBotPlugin) return;

  var STORAGE_KEY = "gb-botplugin-install-dismissed";
  var SESSION_KEY = "gb-botplugin-install-shown";
  var STYLE_ID = "gb-botplugin-suggest-style";
  var BOX_ID = "gb-botplugin-suggest";
  var BASE = "https://github.com/generalbots/generalbots/releases/download/botplugin-latest/";
  var INSTALL_URLS = {
    firefox: BASE + "general-bots-botplugin-firefox.xpi",
    brave: BASE + "general-bots-botplugin-brave.zip"
  };
  var DIALOG_SELECTOR =
    "[aria-modal='true'], dialog[open], [role='dialog'][aria-modal='true']";
  var EDITABLE_SELECTOR =
    "input, textarea, select, [contenteditable]:not([contenteditable='false']), " +
    ".monaco-editor, .xterm, .ace_editor";
  var memory = { detected: false, dismissed: false, shown: false };
  var messageBound = false;

  function t(key, fallback) {
    try {
      if (typeof win.gbT === "function") {
        var value = win.gbT(key, fallback);
        if (value !== undefined && value !== null && String(value).trim()) {
          return String(value);
        }
      }
    } catch (error) { /* use the English fallback */ }
    return fallback;
  }

  function storage(kind) {
    try { return kind === "local" ? win.localStorage : win.sessionStorage; }
    catch (error) { return null; }
  }
  function readStorage(store, key) {
    try { return store && typeof store.getItem === "function" ? store.getItem(key) : null; }
    catch (error) { return null; }
  }
  function writeStorage(store, key, value) {
    try { if (store && typeof store.setItem === "function") store.setItem(key, value); }
    catch (error) { /* private mode: keep the in-memory guard */ }
  }

  function origin() {
    try { return (win.location && win.location.origin) || ""; }
    catch (error) { return ""; }
  }
  function classHas(node, name) {
    if (!node || !node.classList) return false;
    try {
      if (typeof node.classList.contains === "function") return node.classList.contains(name);
    } catch (error) { return false; }
    return (" " + String(node.className || "") + " ").indexOf(" " + name + " ") >= 0;
  }
  function setAttr(node, name, value) {
    if (node && typeof node.setAttribute === "function") node.setAttribute(name, value);
  }
  function element(tag, className, text) {
    var node = doc.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function markerPresent() {
    var root = doc.documentElement;
    if (root && typeof root.getAttribute === "function" &&
        root.getAttribute("data-gb-botplugin") === "present") return true;
    if (typeof doc.getElementById === "function") {
      var marker = doc.getElementById("gb-botplugin-marker");
      if (marker && typeof marker.getAttribute === "function" &&
          marker.getAttribute("content") === "present") return true;
    }
    if (typeof doc.querySelector === "function") {
      try {
        var meta = doc.querySelector('meta[name="gb-botplugin"]');
        if (meta && typeof meta.getAttribute === "function" &&
            meta.getAttribute("content") === "present") return true;
      } catch (error) { /* ignore selector errors in minimal harnesses */ }
    }
    return false;
  }

  function removeSuggestion() {
    var existing = typeof doc.getElementById === "function" ? doc.getElementById(BOX_ID) : null;
    if (!existing) return;
    if (typeof existing.remove === "function") existing.remove();
    else if (existing.parentNode && typeof existing.parentNode.removeChild === "function") {
      existing.parentNode.removeChild(existing);
    }
  }

  function isPresent() {
    if (memory.detected) return true;
    if (markerPresent()) {
      memory.detected = true;
      removeSuggestion();
      return true;
    }
    return false;
  }
  function isDismissed() {
    return memory.dismissed || readStorage(storage("local"), STORAGE_KEY) === "1";
  }
  function isShown() {
    return memory.shown || readStorage(storage("session"), SESSION_KEY) === "1";
  }
  function markDetected() {
    memory.detected = true;
    removeSuggestion();
  }
  function dismiss() {
    memory.dismissed = true;
    writeStorage(storage("local"), STORAGE_KEY, "1");
    removeSuggestion();
    return true;
  }

  function shortcutKind(event) {
    if (!event || !(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return null;
    var key = String(event.key || "").toLowerCase();
    if (!key) {
      if (event.code === "KeyC") return "copy";
      if (event.code === "KeyX") return "cut";
      if (event.code === "KeyV") return "paste";
      return null;
    }
    if (key === "c") return "copy";
    if (key === "x") return "cut";
    if (key === "v") return "paste";
    return null;
  }

  function isEditable(node) {
    if (!node) return false;
    if (node.nodeType === 3) node = node.parentNode;
    if (!node || node.nodeType === 9) return false;
    if (node.isContentEditable === true) return true;
    var tag = String(node.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (typeof node.getAttribute === "function") {
      var editable = node.getAttribute("contenteditable");
      if (editable !== null && editable !== "false") return true;
    }
    if (typeof node.closest === "function") {
      try { if (node.closest(EDITABLE_SELECTOR)) return true; }
      catch (error) { /* ignore unsupported selector engines */ }
    }
    return false;
  }
  function isVisible(el) {
    if (!el || el.hidden === true) return false;
    if (el.getAttribute && el.getAttribute("aria-hidden") === "true") return false;
    if (el.style && (el.style.display === "none" || el.style.visibility === "hidden")) return false;
    return true;
  }
  function fallbackTopDialog() {
    if (typeof doc.querySelectorAll !== "function") return null;
    var list;
    try { list = doc.querySelectorAll(DIALOG_SELECTOR); }
    catch (error) { return null; }
    var top = null;
    for (var i = 0; i < list.length; i += 1) if (isVisible(list[i])) top = list[i];
    return top;
  }
  function topModal() {
    var kb = win.GBKeyboard;
    if (kb && typeof kb.topDialog === "function") {
      try {
        var dialog = kb.topDialog();
        if (dialog) return dialog;
      } catch (error) { /* fall through to the DOM scan */ }
    }
    return fallbackTopDialog();
  }
  function isComposing(event) {
    if (!event) return false;
    var kb = win.GBKeyboard;
    if (kb && typeof kb.isComposing === "function") {
      try { if (kb.isComposing(event)) return true; }
      catch (error) { /* fall through to event flags */ }
    }
    return event.isComposing === true || event.keyCode === 229 || event.which === 229;
  }
  function keyboardAllows(event) {
    if (isComposing(event) || topModal()) return false;
    var kb = win.GBKeyboard;
    if (kb && typeof kb.commandAllowed === "function") {
      try {
        if (!kb.commandAllowed(event, { editor: true })) return false;
      } catch (error) { return false; }
    }
    return true;
  }

  function isExcludedView(options) {
    var opts = options || {};
    if (opts.print || opts.embed || opts.presenter || opts.presenting) return true;
    var body = doc.body;
    var root = doc.documentElement;
    if (classHas(body, "docs-presenting") || classHas(body, "slides-presenting") ||
        classHas(body, "slides-presenter") || classHas(root, "docs-presenting") ||
        classHas(root, "gb-print")) return true;
    try {
      if (typeof win.matchMedia === "function") {
        var media = win.matchMedia("print");
        if (media && media.matches) return true;
      }
    } catch (error) { /* ignore media query failures */ }
    try {
      if (win.self && win.top && win.self !== win.top) return true;
    } catch (error) { return true; }
    var inputMode = win.GBInputMode;
    if (inputMode && typeof inputMode.isActive === "function") {
      var modes = ["docs-present", "slides-present", "slides-touch-present"];
      for (var i = 0; i < modes.length; i += 1) {
        try { if (inputMode.isActive(modes[i])) return true; }
        catch (error) { /* ignore */ }
      }
    }
    if (typeof doc.getElementById === "function") {
      var presenter = doc.getElementById("sd-presenter-mode");
      if (presenter && isVisible(presenter)) return true;
      var touch = doc.getElementById("gb-touch-present");
      if (touch && isVisible(touch)) return true;
    }
    return false;
  }

  function resolveSurface(event, options) {
    var opts = options || {};
    var surface = opts.surface;
    if (typeof surface === "string" && typeof doc.querySelector === "function") {
      try { surface = doc.querySelector(surface); } catch (error) { surface = null; }
    }
    if (!surface && opts.app) {
      var target = event && event.target;
      if (target && target.nodeType === 3) target = target.parentNode;
      var app = String(opts.app);
      if (app === "sheet") app = "sheets";
      if (target && typeof target.closest === "function") {
        try { surface = target.closest('[data-gb-app="' + app + '"]'); }
        catch (error) { surface = null; }
      }
      if (!surface && typeof doc.getElementById === "function") {
        var rootId = app === "docs" ? "docs-app"
          : (app === "sheets" ? "sheet-app" : (app === "slides" ? "slides-app" : ""));
        if (rootId) surface = doc.getElementById(rootId);
      }
    }
    return surface || null;
  }

  function targetBelongs(event, options) {
    var target = event && event.target;
    if (target && target.nodeType === 3) target = target.parentNode;
    var surface = resolveSurface(event, options);
    var neutral = !target || target === doc.body || target === doc.documentElement;
    var inside = !!(surface && target && (target === surface ||
      (typeof surface.contains === "function" && surface.contains(target))));
    if (surface && !neutral) return inside;
    if (isEditable(target)) return inside;
    if (surface) return neutral;
    return true;
  }

  function canSuggest(event, options) {
    if (!shortcutKind(event)) return false;
    if (isPresent() || isDismissed() || isShown()) return false;
    if (isExcludedView(options)) return false;
    if (!keyboardAllows(event)) return false;
    return targetBelongs(event, options);
  }

  function ensureStyle() {
    if (typeof doc.getElementById === "function" && doc.getElementById(STYLE_ID)) return;
    if (!doc.createElement) return;
    var style = doc.createElement("style");
    style.id = STYLE_ID;
    setAttr(style, "id", STYLE_ID);
    style.textContent = [
      ".gb-botplugin-suggest{position:fixed;left:50%;bottom:var(--id-space-4,16px);transform:translateX(-50%);z-index:var(--z-toast,9500);display:flex;flex-wrap:wrap;align-items:center;gap:var(--id-space-2,8px) var(--id-space-3,12px);max-width:min(720px,calc(100vw - 24px));padding:var(--id-space-3,12px);border:1px solid var(--id-line);border-radius:var(--id-radius-card,12px);background:var(--id-paper);color:var(--id-ink);box-shadow:var(--id-shadow-float);font:var(--id-text-sm,13px)/1.45 var(--id-font-sans,system-ui,sans-serif);box-sizing:border-box;}",
      ".gb-botplugin-suggest[hidden]{display:none;}",
      ".gb-botplugin-suggest-text{flex:1 1 240px;min-width:0;}",
      ".gb-botplugin-suggest-title{display:block;font-weight:600;}",
      ".gb-botplugin-suggest-body{margin:2px 0 0;color:var(--id-muted);}",
      ".gb-botplugin-suggest-actions{display:flex;flex-wrap:wrap;align-items:center;gap:var(--id-space-2,8px);}",
      ".gb-botplugin-suggest-link{display:inline-flex;align-items:center;min-height:32px;padding:0 var(--id-space-3,12px);border:1px solid var(--id-accent);border-radius:var(--id-radius-control,8px);background:var(--id-accent);color:var(--id-on-accent);font-weight:600;text-decoration:none;white-space:nowrap;}",
      ".gb-botplugin-suggest-link:hover{background:var(--id-accent-hover);border-color:var(--id-accent-hover);}",
      ".gb-botplugin-suggest-dismiss{min-height:32px;padding:0 var(--id-space-3,12px);border:1px solid var(--id-line);border-radius:var(--id-radius-control,8px);background:transparent;color:var(--id-ink);font:inherit;cursor:pointer;}",
      ".gb-botplugin-suggest-dismiss:hover{background:var(--id-fill);}",
      ".gb-botplugin-suggest-link:focus-visible,.gb-botplugin-suggest-dismiss:focus-visible{outline:none;box-shadow:var(--id-focus);}",
      "@media (max-width:520px){.gb-botplugin-suggest{left:var(--id-space-2,8px);right:var(--id-space-2,8px);bottom:var(--id-space-2,8px);transform:none;max-width:none;}}",
      "@media print{.gb-botplugin-suggest{display:none !important;}}"
    ].join("");
    var parent = doc.head || doc.documentElement || doc.body;
    if (parent && typeof parent.appendChild === "function") parent.appendChild(style);
  }

  function buildBox() {
    ensureStyle();
    var box = element("div", "gb-botplugin-suggest");
    box.id = BOX_ID;
    setAttr(box, "id", BOX_ID);
    setAttr(box, "role", "status");
    setAttr(box, "aria-live", "polite");
    setAttr(box, "aria-atomic", "true");
    setAttr(box, "aria-label", t("botplugin-suggest-region", "General Bots browser extension"));
    setAttr(box, "data-gb-botplugin-suggest", "1");

    var textWrap = element("div", "gb-botplugin-suggest-text");
    textWrap.appendChild(element("strong", "gb-botplugin-suggest-title",
      t("botplugin-suggest-title", "Install the General Bots extension")));
    textWrap.appendChild(element("p", "gb-botplugin-suggest-body",
      t("botplugin-suggest-body",
        "Copy, paste and cut can be smarter in Docs, Sheets and Slides with the General Bots browser extension.")));
    box.appendChild(textWrap);

    var actions = element("div", "gb-botplugin-suggest-actions");
    var links = [
      ["firefox", INSTALL_URLS.firefox, "botplugin-suggest-firefox", "Install for Firefox (.xpi)"],
      ["brave", INSTALL_URLS.brave, "botplugin-suggest-brave", "Install for Brave (.zip)"]
    ];
    for (var i = 0; i < links.length; i += 1) {
      var spec = links[i];
      var link = element("a", "gb-botplugin-suggest-link", t(spec[2], spec[3]));
      setAttr(link, "href", spec[1]);
      setAttr(link, "target", "_blank");
      setAttr(link, "rel", "noopener noreferrer");
      setAttr(link, "data-gb-botplugin-install", spec[0]);
      actions.appendChild(link);
    }
    var dismissLabel = t("botplugin-suggest-dismiss", "Dismiss");
    var button = element("button", "gb-botplugin-suggest-dismiss", dismissLabel);
    setAttr(button, "type", "button");
    setAttr(button, "aria-label", dismissLabel);
    setAttr(button, "title", dismissLabel);
    button.addEventListener("click", function () { dismiss(); });
    actions.appendChild(button);
    box.appendChild(actions);
    box.addEventListener("keydown", function (event) {
      if (event && event.key === "Escape") dismiss();
    });
    return box;
  }

  function showSuggestion(options, event) {
    if (isPresent() || isDismissed() || isShown()) return null;
    if (isExcludedView(options)) return null;
    if (event && !targetBelongs(event, options)) return null;
    if (!doc.body || typeof doc.createElement !== "function") return null;
    memory.shown = true;
    writeStorage(storage("session"), SESSION_KEY, "1");
    removeSuggestion();
    var box = buildBox();
    if (!box) return null;
    doc.body.appendChild(box);
    return box;
  }
  function onClipboardShortcut(event, options) {
    if (!canSuggest(event, options)) return false;
    return !!showSuggestion(options || {}, event);
  }

  function onMessage(event) {
    if (!event || !event.data || typeof event.data !== "object") return;
    if (event.data.type !== "GB_BOTPLUGIN_READY") return;
    var expected = origin();
    if (!expected || event.origin !== expected) return;
    if (event.source !== undefined && event.source !== null && event.source !== win) return;
    markDetected();
  }
  function installHandshake() {
    if (messageBound || typeof win.addEventListener !== "function") return;
    messageBound = true;
    win.addEventListener("message", onMessage);
    var expected = origin();
    if (!expected || typeof win.postMessage !== "function") return;
    try { win.postMessage({ type: "GB_BOTPLUGIN_PING" }, expected); }
    catch (error) { /* the extension, when present, also announces itself */ }
  }

  var api = {
    version: "4799",
    storageKey: STORAGE_KEY,
    sessionKey: SESSION_KEY,
    installUrls: { firefox: INSTALL_URLS.firefox, brave: INSTALL_URLS.brave },
    isPresent: isPresent,
    isExtensionPresent: isPresent,
    isInstalled: isPresent,
    isDismissed: isDismissed,
    isShown: isShown,
    clipboardShortcut: shortcutKind,
    canSuggest: canSuggest,
    onClipboardShortcut: onClipboardShortcut,
    maybeSuggest: onClipboardShortcut,
    suggestInstall: function (app, options) {
      return showSuggestion(Object.assign({}, options || {}, { app: app }), null);
    },
    showInstallSuggestion: function (options) { return showSuggestion(options || {}, null); },
    dismiss: dismiss,
    dismissInstallSuggestion: dismiss,
    remove: removeSuggestion
  };
  win.GBBotPlugin = api;
  win.GBBotPluginBridge = api;
  installHandshake();
})(window, document);
