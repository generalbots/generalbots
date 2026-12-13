"use strict";

/* #3611 — one coordinator for surfaces that temporarily own the keyboard,
   the pointer or the fullscreen element. Modes form a stack (preview over
   remote, presentation over editor), so Escape always leaves the top mode
   first and the surface underneath keeps its state. Every mode gets a
   visible, localized exit control and — when it forwards keyboard input —
   a release control. Status labels carry the destination only, never file
   paths, hosts or screen contents. */
(function (window, document) {
  if (window.GBInputMode) return;

  var STYLE_ID = "gb-input-mode-css";
  var BAR_ID = "gb-input-mode-bar";
  var stack = [];
  var bar = null;
  var base = null;
  var bound = false;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback, params || {});
      if (value !== null && value !== undefined && value !== "") return String(value);
    }
    return fallback;
  }

  function ensureStyles() {
    if (document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = [
      ".gb-input-mode-bar{position:fixed;top:10px;left:50%;transform:translateX(-50%);",
      "z-index:var(--z-top,9999);display:flex;align-items:center;gap:8px;max-width:calc(100vw - 24px);",
      "padding:6px 8px 6px 12px;border-radius:var(--id-radius-pill,999px);",
      "background:color-mix(in srgb,var(--id-ink,#111) 92%,transparent);color:var(--id-paper,#fff);",
      "box-shadow:var(--id-shadow-float,0 4px 16px rgba(0,0,0,.3));",
      "font:12px/1.4 var(--id-font-sans,ui-sans-serif,system-ui,sans-serif);}",
      ".gb-input-mode-bar .gbim-label{font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:34vw;}",
      ".gb-input-mode-bar .gbim-dest{opacity:.72;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:30vw;}",
      ".gb-input-mode-bar .gbim-actions{display:flex;gap:6px;align-items:center;flex:none;}",
      ".gb-input-mode-bar .gbim-btn{font:inherit;color:inherit;background:transparent;",
      "border:1px solid color-mix(in srgb,var(--id-paper,#fff) 28%,transparent);",
      "border-radius:var(--id-radius-pill,999px);padding:4px 10px;cursor:pointer;white-space:nowrap;}",
      ".gb-input-mode-bar .gbim-btn:hover{background:color-mix(in srgb,var(--id-paper,#fff) 14%,transparent);}",
      ".gb-input-mode-bar .gbim-btn:focus-visible{box-shadow:var(--id-focus,0 0 0 2px #fff);outline:none;}",
      ".gb-input-mode-bar .gbim-exit{font-weight:600;}",
      "@media (max-width:520px){.gb-input-mode-bar .gbim-dest{display:none;}",
      ".gb-input-mode-bar .gbim-label{max-width:44vw;}}"
    ].join("");
    (document.head || document.documentElement).appendChild(style);
  }

  function safeText(value) {
    if (value === null || value === undefined) return "";
    var text = String(value).replace(/\s+/g, " ").trim();
    if (!text) return "";
    if (text.length > 90) return "";
    if (/[/\\]|:\/\/|@|\.\./.test(text)) return "";
    return text;
  }

  function isEditable(node) {
    if (!node || node.nodeType !== 1) return false;
    var tag = node.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (node.isContentEditable === true) return true;
    return typeof node.closest === "function" &&
      !!node.closest("input,textarea,select,[contenteditable='true'],.monaco-editor,.xterm");
  }

  function saveBase() {
    if (base || stack.length) return;
    var range = null;
    var selection = window.getSelection ? window.getSelection() : null;
    if (selection && selection.rangeCount) {
      try { range = selection.getRangeAt(0).cloneRange(); } catch (error) { range = null; }
    }
    base = {
      active: document.activeElement,
      range: range,
      x: window.scrollX || 0,
      y: window.scrollY || 0,
      zoom: (document.body && document.body.style.zoom) || ""
    };
  }

  function restoreBase() {
    if (!base) return;
    var saved = base;
    base = null;
    try {
      if (saved.active && saved.active.isConnected && typeof saved.active.focus === "function") {
        saved.active.focus({ preventScroll: true });
      }
    } catch (error) { /* the source element may belong to a closed panel */ }
    try {
      if (saved.range && window.getSelection) {
        var selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(saved.range);
      }
    } catch (error) { /* a detached selection cannot be restored */ }
    try { window.scrollTo(saved.x, saved.y); } catch (error) { /* no scroll support */ }
    if (document.body && saved.zoom !== "") document.body.style.zoom = saved.zoom;
  }

  function ensureBar() {
    if (bar) return bar;
    ensureStyles();
    bar = document.createElement("div");
    bar.id = BAR_ID;
    bar.className = "gb-input-mode-bar";
    bar.setAttribute("role", "status");
    bar.setAttribute("aria-live", "polite");
    var label = document.createElement("span");
    label.className = "gbim-label";
    var dest = document.createElement("span");
    dest.className = "gbim-dest";
    var actions = document.createElement("span");
    actions.className = "gbim-actions";
    bar.appendChild(label);
    bar.appendChild(dest);
    bar.appendChild(actions);
    return bar;
  }

  function top() {
    return stack.length ? stack[stack.length - 1] : null;
  }

  function fullscreenElementOf(mode) {
    return (mode && mode.fullscreenElement) || document.documentElement;
  }

  function hostFor(mode) {
    var fullscreen = document.fullscreenElement;
    if (mode && fullscreen && fullscreen === fullscreenElementOf(mode)) return fullscreen;
    return document.body || document.documentElement;
  }

  function attachBar(mode) {
    if (!bar || !mode || !mode.bar) return;
    var host = hostFor(mode);
    if (bar.parentNode !== host) host.appendChild(bar);
  }

  function button(label, className, onClick) {
    var node = document.createElement("button");
    node.type = "button";
    node.className = "gbim-btn " + className;
    node.textContent = label;
    node.addEventListener("click", onClick);
    return node;
  }

  function renderBar() {
    var mode = top();
    var body = document.body || document.documentElement;
    if (!bar) return;
    if (!mode) {
      bar.style.display = "none";
      if (bar.parentNode && bar.parentNode !== body) body.appendChild(bar);
      body.classList.remove("gb-input-active");
      body.removeAttribute("data-gb-input-mode");
      return;
    }
    body.classList.add("gb-input-active");
    body.setAttribute("data-gb-input-mode", mode.name);
    if (!mode.bar) {
      bar.style.display = "none";
      return;
    }
    bar.style.display = "flex";
    var label = bar.querySelector(".gbim-label");
    var dest = bar.querySelector(".gbim-dest");
    var actions = bar.querySelector(".gbim-actions");
    if (label) label.textContent = mode.label;
    var destination = safeText(mode.destination);
    if (dest) {
      if (mode.notice) dest.textContent = mode.notice;
      else if (mode.keyboard && destination) {
        dest.textContent = t("input-mode-forwarded", "Input is going to { $destination }", {
          destination: destination
        });
      } else if (mode.keyboard) {
        dest.textContent = t("input-mode-keyboard-open", "Keyboard input is captured");
      } else {
        dest.textContent = "";
      }
    }
    if (!actions) return;
    actions.textContent = "";
    if (mode.keyboard) {
      var releaseLabel = mode.keyboardReleased
        ? t("input-mode-keyboard-released", "Keyboard released. Click the surface to send input again.")
        : t("input-mode-release-keyboard", "Release keyboard");
      if (!mode.keyboardReleased) {
        actions.appendChild(button(mode.releaseLabel || releaseLabel, "gbim-release", function () {
          releaseKeyboard();
        }));
      }
    }
    actions.appendChild(button(mode.exitLabel, "gbim-exit", function () {
      exit(mode.name, { reason: "button" });
    }));
  }

  function requestFullscreen(mode) {
    var el = fullscreenElementOf(mode);
    if (!el || typeof el.requestFullscreen !== "function") return;
    mode.fullscreenRequested = true;
    var pending = el.requestFullscreen({ navigationUI: "hide" });
    if (pending && typeof pending.catch === "function") {
      pending.catch(function () { mode.fullscreenRequested = false; });
    }
  }

  function exitFullscreen(mode) {
    var el = fullscreenElementOf(mode);
    if (!mode.fullscreenRequested) return;
    if (document.fullscreenElement !== el) return;
    try {
      var pending = document.exitFullscreen();
      if (pending && typeof pending.catch === "function") pending.catch(function () {});
    } catch (error) { /* browser already left fullscreen */ }
  }

  function focusMode(mode) {
    if (!mode) return;
    if (mode.keyboardReleased) return;
    var target = mode.focus;
    if (target && typeof target.focus === "function") {
      try { target.focus({ preventScroll: true }); } catch (error) { target.focus(); }
    }
  }

  function enter(options) {
    if (!options || !options.name) return null;
    var existing = find(options.name);
    if (existing) return existing;
    saveBase();
    var mode = {
      name: String(options.name),
      label: options.label || t(options.labelKey || "input-mode-active", options.labelFallback || options.name),
      destination: options.destination || "",
      keyboard: !!options.keyboard,
      escape: options.escape !== false,
      keyboardReleased: false,
      notice: "",
      fullscreenElement: options.fullscreenElement || null,
      fullscreenRequested: false,
      exitOnFullscreenLoss: !!options.exitOnFullscreenLoss,
      bar: options.bar !== false,
      focus: options.focus || null,
      releaseLabel: options.releaseLabel || "",
      exitLabel: options.exitLabel ||
        t(options.exitLabelKey || "input-mode-exit", options.exitFallback || "Exit"),
      onExit: typeof options.onExit === "function" ? options.onExit : null,
      onReleaseKeyboard: typeof options.onReleaseKeyboard === "function" ? options.onReleaseKeyboard : null,
      onFullscreenChange: typeof options.onFullscreenChange === "function" ? options.onFullscreenChange : null
    };
    if (options.fullscreen) mode.fullscreenRequested = true;
    stack.push(mode);
    ensureBar();
    bind();
    if (mode.bar) attachBar(mode);
    renderBar();
    focusMode(mode);
    if (mode.fullscreenRequested) requestFullscreen(mode);
    return mode;
  }

  function find(name) {
    for (var i = stack.length - 1; i >= 0; i--) {
      if (stack[i].name === name) return stack[i];
    }
    return null;
  }

  function exit(name, options) {
    var reason = (options && options.reason) || "api";
    var index = -1;
    if (name) {
      for (var i = stack.length - 1; i >= 0; i--) {
        if (stack[i].name === name) { index = i; break; }
      }
    } else if (stack.length) {
      index = stack.length - 1;
    }
    if (index < 0) return false;
    var mode = stack[index];
    stack.splice(index, 1);
    // Move the bar out of the surface before the caller removes that surface.
    if (bar && bar.parentNode && bar.parentNode !== document.body) {
      (document.body || document.documentElement).appendChild(bar);
    }
    exitFullscreen(mode);
    if (!stack.length) {
      restoreBase();
    } else {
      focusMode(top());
    }
    attachBar(top());
    renderBar();
    if (mode.onExit) {
      try { mode.onExit(reason, mode); } catch (error) {
        if (window.gbLogError) window.gbLogError(error, "GBInputMode.onExit");
      }
    }
    return true;
  }

  function releaseKeyboard() {
    var mode = top();
    if (!mode) return false;
    if (!mode.keyboard) return false;
    if (mode.onReleaseKeyboard) {
      try { mode.onReleaseKeyboard(mode); } catch (error) {
        if (window.gbLogError) window.gbLogError(error, "GBInputMode.releaseKeyboard");
      }
    } else if (mode.focus && typeof mode.focus.blur === "function") {
      try { mode.focus.blur(); } catch (error) { /* already unfocused */ }
    } else if (document.activeElement && document.activeElement !== document.body &&
      typeof document.activeElement.blur === "function") {
      document.activeElement.blur();
    }
    if (document.exitPointerLock) {
      try { document.exitPointerLock(); } catch (error) { /* pointer was not locked */ }
    }
    mode.keyboardReleased = true;
    mode.notice = t("input-mode-keyboard-released",
      "Keyboard released. Click the surface to send input again.");
    renderBar();
    var release = bar && bar.querySelector(".gbim-release");
    if (release && typeof release.focus === "function") release.focus();
    return true;
  }

  function isActive(name) {
    return !!find(name);
  }

  function isKeyboardReleased(name) {
    var mode = find(name);
    return !!(mode && mode.keyboardReleased);
  }

  function setFullscreen(name, enabled) {
    var mode = find(name);
    if (!mode) return false;
    if (enabled) {
      if (!mode.fullscreenRequested) {
        mode.fullscreenRequested = true;
        requestFullscreen(mode);
      }
    } else {
      exitFullscreen(mode);
      mode.fullscreenRequested = false;
    }
    return true;
  }

  function confirm(message) {
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      return new Promise(function (resolve) {
        try {
          window.GBModal.confirm(message, function () { resolve(true); }, function () { resolve(false); });
        } catch (error) {
          resolve(typeof window.confirm === "function" ? window.confirm(message) : false);
        }
      });
    }
    return Promise.resolve(typeof window.confirm === "function" ? window.confirm(message) : false);
  }

  function onKey(event) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    var mode = top();
    if (!mode || !mode.escape) return;
    if (isEditable(event.target)) return;
    if (window.GBKeyboard && typeof window.GBKeyboard.commandAllowed === "function" &&
      !window.GBKeyboard.commandAllowed(event, { dialog: true })) return;
    event.preventDefault();
    event.stopPropagation();
    exit(mode.name, { reason: "escape" });
  }

  function onFullscreenChange() {
    var mode = top();
    if (!mode || !mode.fullscreenRequested) return;
    var isFullscreen = document.fullscreenElement === fullscreenElementOf(mode);
    if (mode.onFullscreenChange) {
      try { mode.onFullscreenChange(isFullscreen, mode); } catch (error) {
        if (window.gbLogError) window.gbLogError(error, "GBInputMode.onFullscreenChange");
      }
    }
    if (!isFullscreen && mode.exitOnFullscreenLoss) {
      exit(mode.name, { reason: "fullscreen" });
      return;
    }
    attachBar(mode);
    renderBar();
  }

  function bind() {
    if (bound) return;
    bound = true;
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("fullscreenchange", onFullscreenChange, true);
    document.addEventListener("webkitfullscreenchange", onFullscreenChange, true);
  }

  window.GBInputMode = {
    enter: enter,
    exit: exit,
    isActive: isActive,
    isKeyboardReleased: isKeyboardReleased,
    releaseKeyboard: releaseKeyboard,
    setFullscreen: setFullscreen,
    confirm: confirm,
    top: top,
    stack: function () { return stack.slice(); }
  };
})(window, document);
