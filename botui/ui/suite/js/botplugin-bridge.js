"use strict";
/*
 * #4799 — optional BotPlugin install hint. This is a presence hint only:
 * the host editor retains its clipboard and keyboard behavior.
 */
(function (win, doc) {
  if (!win || !doc || win.GBBotPluginBridge) return;

  var DISMISS_KEY = "gb-office-botplugin-dismissed-v1";
  var SESSION_KEY = "gb-office-botplugin-shown-v1";
  var SELECTORS = {
    docs: "[data-gb-app='docs'] article[contenteditable='true']",
    sheet: "[data-gb-app='sheets'] .virtual-grid",
    slides: "[data-gb-app='slides'] .sl-canvas"
  };
  var DOWNLOAD = "https://github.com/generalbots/generalbots/releases/download/botplugin-latest/";
  var shown = false;
  var dismissed = false;
  var banner = null;

  function extensionPresent() {
    var root = doc.documentElement;
    if (root && root.getAttribute("data-gb-botplugin") === "present") return true;
    return !!doc.querySelector('meta[name="gb-botplugin"][content="present"]');
  }

  function removeHint() {
    if (banner) banner.remove();
    banner = null;
  }

  function readFlag(storeName, key) {
    try { return win[storeName].getItem(key) === "1"; } catch (error) { return false; }
  }

  function writeFlag(storeName, key) {
    try { win[storeName].setItem(key, "1"); } catch (error) { /* session memory remains */ }
  }

  // Do not guess that an extension is absent in a generic desktop shell or
  // embedded/shared/presenter route where the manifest does not inject it.
  function visible(element) {
    return !!element && !element.hidden && element.getAttribute("aria-hidden") !== "true" &&
      (!element.style || element.style.display !== "none");
  }

  function eligiblePage(app) {
    if (win.top !== win || doc.readyState !== "complete") return false;
    var url;
    try { url = new URL(win.location.href); } catch (error) { return false; }
    var host = url.hostname;
    var hosted = url.protocol === "https:" &&
      /(^|\.)(generalbots\.org|generalbots\.com|pragmatismo\.com\.br)$/.test(host);
    var local = url.protocol === "http:" && (host === "localhost" || host === "127.0.0.1");
    if (!hosted && !local) return false;
    if (url.pathname !== "/suite/" + app + "/" &&
        url.pathname !== "/suite/" + app + "/" + app + ".html") return false;
    if (["embed", "print", "present", "presenter"].some(function (key) { return url.searchParams.has(key); })) return false;
    if (visible(doc.getElementById("sd-presenter-mode")) ||
        doc.querySelector("body.docs-presenting") || doc.fullscreenElement) return false;
    return !win.matchMedia || !win.matchMedia("print").matches;
  }

  function modalActive() {
    return Array.prototype.some.call(
      doc.querySelectorAll("dialog[open], [aria-modal='true']"), visible);
  }

  function inEditor(event, app) {
    var target = event.target;
    if (!target || typeof target.closest !== "function" || !target.closest(SELECTORS[app])) return false;
    // A field nested in a document/slides surface may have its own editor.
    // Sheet grid cell inputs belong to the intended spreadsheet surface.
    if (app !== "sheet" && target.closest("input, textarea, select, [contenteditable='false']")) return false;
    return true;
  }

  function dismiss() {
    dismissed = true;
    writeFlag("localStorage", DISMISS_KEY);
    removeHint();
  }

  function injectStyle() {
    if (doc.getElementById("gb-office-botplugin-hint-style")) return;
    var style = doc.createElement("style");
    style.id = "gb-office-botplugin-hint-style";
    style.textContent =
      ".gb-office-botplugin-hint{position:fixed;inset-inline-end:var(--id-space-4);" +
      "bottom:var(--id-space-4);z-index:100;max-width:min(24rem,calc(100vw - 2 * var(--id-space-4)));" +
      "box-sizing:border-box;padding:var(--id-space-3);border:1px solid var(--id-line);" +
      "background:var(--id-paper);color:var(--id-ink);border-radius:var(--id-radius-panel);" +
      "box-shadow:var(--id-shadow-float);font-size:var(--id-text-sm);}" +
      ".gb-office-botplugin-hint p{margin:0 0 var(--id-space-2);}" +
      ".gb-office-botplugin-actions{display:flex;flex-wrap:wrap;align-items:center;gap:var(--id-space-2);}" +
      ".gb-office-botplugin-actions a{color:var(--id-accent-text);text-decoration:underline;}" +
      ".gb-office-botplugin-actions a:focus-visible,.gb-office-botplugin-actions button:focus-visible{" +
      "outline:none;box-shadow:var(--id-focus);}" +
      "body.docs-presenting .gb-office-botplugin-hint,:fullscreen .gb-office-botplugin-hint," +
      "body:has(#sd-presenter-mode:not([style*='display: none']):not([style*='display:none'])) .gb-office-botplugin-hint" +
      "{display:none!important;}@media print{.gb-office-botplugin-hint{display:none!important;}}";
    (doc.head || doc.body).appendChild(style);
  }

  function link(key, label, suffix) {
    var a = doc.createElement("a");
    a.href = DOWNLOAD + suffix;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    a.referrerPolicy = "no-referrer";
    a.textContent = label;
    a.setAttribute("data-i18n", key);
    return a;
  }

  function showHint() {
    if (!doc.body) return false;
    injectStyle();
    banner = doc.createElement("aside");
    banner.className = "gb-office-botplugin-hint";
    var message = doc.createElement("p");
    message.setAttribute("role", "status");
    message.setAttribute("aria-live", "polite");
    message.setAttribute("data-i18n", "office-botplugin-suggest");
    message.textContent = typeof win.gbT === "function" ?
      win.gbT("office-botplugin-suggest", "The General Bots extension is not detected here. Install it for optional office assistance. Native clipboard shortcuts still work.") :
      "The General Bots extension is not detected here. Install it for optional office assistance. Native clipboard shortcuts still work.";
    banner.appendChild(message);
    var actions = doc.createElement("div");
    actions.className = "gb-office-botplugin-actions";
    actions.appendChild(link("office-botplugin-firefox", typeof win.gbT === "function" ?
      win.gbT("office-botplugin-firefox", "Firefox (.xpi)") : "Firefox (.xpi)",
      "general-bots-botplugin-firefox.xpi"));
    actions.appendChild(link("office-botplugin-brave", typeof win.gbT === "function" ?
      win.gbT("office-botplugin-brave", "Brave (.zip)") : "Brave (.zip)",
      "general-bots-botplugin-brave.zip"));
    var close = doc.createElement("button");
    close.type = "button";
    close.className = "btn-secondary";
    close.setAttribute("data-i18n", "office-botplugin-dismiss");
    close.textContent = typeof win.gbT === "function" ?
      win.gbT("office-botplugin-dismiss", "Dismiss") : "Dismiss";
    close.addEventListener("click", dismiss);
    actions.appendChild(close);
    banner.appendChild(actions);
    doc.body.appendChild(banner);
    shown = true;
    writeFlag("sessionStorage", SESSION_KEY);
    return true;
  }

  function consider(event, app) {
    if (!Object.prototype.hasOwnProperty.call(SELECTORS, app) || !event ||
        !event.isTrusted || event.isComposing || event.keyCode === 229 || event.which === 229 ||
        event.repeat || event.altKey || event.shiftKey || !(event.ctrlKey || event.metaKey) ||
        !/^[cvx]$/i.test(String(event.key || ""))) return false;
    if (extensionPresent()) { removeHint(); return false; }
    if (shown || dismissed || readFlag("localStorage", DISMISS_KEY) ||
        readFlag("sessionStorage", SESSION_KEY) || !eligiblePage(app) || !inEditor(event, app)) return false;
    if ((win.GBKeyboard && !win.GBKeyboard.commandAllowed(event, { editor: true })) || modalActive()) return false;
    // The native operation may continue in this same event. No keyboard
    // prevention, propagation changes, clipboard APIs or document contents.
    return showHint();
  }

  if (typeof win.MutationObserver === "function" && doc.documentElement) {
    var observer = new win.MutationObserver(function () {
      if (extensionPresent()) removeHint();
    });
    observer.observe(doc.documentElement, { attributes: true, attributeFilter: ["data-gb-botplugin"] });
  }
  win.GBBotPluginBridge = { extensionPresent: extensionPresent, consider: consider };
})(window, document);
