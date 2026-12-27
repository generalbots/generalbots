"use strict";
/*
 * #3422 — one accessible confirmation / prompt implementation for the suite.
 *
 * Contract (all three return a Promise):
 *   GBModal.confirm(message, [title], [onYes], [onNo])  -> Promise<boolean>
 *   GBModal.prompt(message, [defaultValue], [title], [onOk]) -> Promise<string|null>
 *   GBModal.alert(message, [title], [onOk])             -> Promise<void>
 *
 * The legacy callback signatures still work (`confirm(msg, cb)`,
 * `confirm(msg, title, cbYes, cbNo)`, `prompt(msg, value, title, cb)`), and the
 * callback fires before the Promise settles. A second overload accepts an
 * options object as the second argument: { title, confirmLabel, cancelLabel,
 * destructive }.
 *
 * Behaviour is identical for mouse, touch and keyboard: the dialog lives in a
 * portal, traps Tab, closes on Escape, accepts on Enter (or the focused
 * button), restores focus to the invoking element, and never falls back to
 * `window.confirm()`/`window.prompt()` while a document is available.
 */
var GBModal = window.GBModal || (function () {
  var STYLE_ID = "gb-modal-style";
  var activeDialog = null;
  var pending = [];
  var activePromise = null;

  function tr(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
        text = text.split("{ " + name + " }").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function ensureStyle() {
    if (!document || !document.body || document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = [
      ".gb-modal-backdrop{position:fixed;inset:0;z-index:calc(var(--z-system,2000) + 100);display:flex;align-items:center;justify-content:center;padding:var(--id-space-4);background:color-mix(in srgb,var(--id-ink) 38%,transparent);}",
      ".gb-modal{width:min(440px,100%);max-height:calc(100vh - 32px);overflow:auto;display:flex;flex-direction:column;gap:var(--id-space-3);padding:var(--id-space-5);background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-card);box-shadow:var(--id-shadow-float);font-family:var(--id-font-sans);font-size:var(--id-text-sm);}",
      ".gb-modal:focus{outline:none;}",
      ".gb-modal-title{margin:0;font-size:var(--id-text-md);font-weight:600;line-height:1.3;}",
      ".gb-modal-message{margin:0;color:var(--id-text);line-height:1.5;white-space:pre-line;overflow-wrap:anywhere;}",
      ".gb-modal-input{width:100%;box-sizing:border-box;height:32px;padding:0 var(--id-space-2);background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-control);font-family:inherit;font-size:var(--id-text-sm);}",
      ".gb-modal-textarea{height:auto;min-height:120px;padding:8px var(--id-space-2);line-height:1.45;resize:vertical;}",
      ".gb-modal-input:focus-visible{outline:none;box-shadow:var(--id-focus);border-color:var(--id-accent);}",
      ".gb-modal-actions{display:flex;justify-content:flex-end;gap:var(--id-space-2);flex-wrap:wrap;}",
      ".gb-modal-btn{min-height:30px;padding:0 var(--id-space-3);border:1px solid var(--id-line);border-radius:var(--id-radius-control);background:var(--id-surface-solid);color:var(--id-ink);font-family:inherit;font-size:var(--id-text-sm);cursor:pointer;}",
      ".gb-modal-btn:hover{background:var(--id-hover-bg);}",
      ".gb-modal-btn:focus-visible{outline:none;box-shadow:var(--id-focus);}",
      ".gb-modal-btn.primary{background:var(--id-accent);border-color:var(--id-accent);color:var(--id-on-accent);}",
      ".gb-modal-btn.primary:hover{background:var(--id-accent-hover);}",
      ".gb-modal-btn.danger{background:var(--id-danger);border-color:var(--id-danger);color:var(--id-surface-solid);}",
      "@media (max-width:520px){.gb-modal{padding:var(--id-space-4);}.gb-modal-actions{flex-direction:column-reverse;}.gb-modal-btn{width:100%;}}",
      "@media (prefers-reduced-motion:reduce){.gb-modal-backdrop,.gb-modal{animation:none;transition:none;}}",
    ].join("");
    (document.head || document.body).appendChild(style);
  }

  function focusables(root) {
    return Array.prototype.slice.call(
      root.querySelectorAll('button:not([disabled]),input:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])')
    ).filter(function (el) {
      return el.offsetParent !== null || el === document.activeElement;
    });
  }

  function settle(dialog, result) {
    if (!dialog || dialog.settled) return;
    dialog.settled = true;
    if (dialog.sensitive && dialog.input) dialog.input.value = "";
    if (dialog.unbindAbort) dialog.unbindAbort();
    var index = pending.indexOf(dialog);
    if (index !== -1) pending.splice(index, 1);
    // While the promise settles the dialog is pending: both actions are
    // disabled so a second click/Enter cannot submit twice, and the dialog
    // reports busy to assistive technology until it leaves the DOM.
    if (dialog.root) dialog.root.setAttribute("aria-busy", "true");
    if (dialog.acceptBtn) dialog.acceptBtn.disabled = true;
    if (dialog.cancelBtn) dialog.cancelBtn.disabled = true;
    if (dialog.backdrop && dialog.backdrop.parentNode) dialog.backdrop.parentNode.removeChild(dialog.backdrop);
    document.removeEventListener("keydown", dialog.onKeydown, true);
    if (activeDialog === dialog) {
      activeDialog = null;
      activePromise = null;
    } else {
      dialog.restoreFocus = false;
    }
    var previous = dialog.previousFocus;
    if (dialog.restoreFocus !== false && previous && document.contains(previous) && typeof previous.focus === "function") {
      try { previous.focus(); } catch (e) { /* focus restoration is best effort */ }
    }
    dialog.finish(result);
    showNext();
  }

  /* #3829 — a native `dialog.showModal()` paints in the browser top layer,
   * which is above anything appended to <body>. The compose dialog is opened
   * that way, so a body-level confirmation was painted underneath the composer:
   * elementFromPoint returned the composer, a real tap did nothing and Escape
   * closed the composer instead of the question. Mount the confirmation inside
   * the open modal dialog so it is rendered by the same top layer (and its
   * subtree, which keeps GBKeyboard's top-dialog containment check working). */
  function openDialogHost() {
    if (!document || typeof document.querySelectorAll !== "function") return null;
    var dialogs;
    try {
      dialogs = document.querySelectorAll("dialog[open]");
    } catch (error) {
      return null;
    }
    var host = null;
    var modalHost = null;
    for (var i = 0; i < dialogs.length; i += 1) {
      var dialog = dialogs[i];
      if (!dialog || typeof dialog.appendChild !== "function") continue;
      host = dialog;
      var modal = false;
      if (typeof dialog.matches === "function") {
        try { modal = dialog.matches(":modal"); } catch (error) { modal = false; }
      }
      if (modal) modalHost = dialog;
    }
    return modalHost || host;
  }

  function mount(backdrop) {
    var host = openDialogHost();
    if (host) {
      host.appendChild(backdrop);
      return host;
    }
    document.body.appendChild(backdrop);
    return document.body;
  }

  function showNext() {
    if (activeDialog || !pending.length) return;
    var dialog = pending.shift();
    activeDialog = dialog;
    dialog.previousFocus = document.activeElement;
    mount(dialog.backdrop);
    var target = dialog.prefersCancel && dialog.cancelBtn ? dialog.cancelBtn : dialog.acceptBtn;
    if (dialog.input) target = dialog.input;
    try { target.focus(); } catch (e) { /* ignore */ }
    if (dialog.input && dialog.input.select) dialog.input.select();
    activePromise = dialog.sensitive ? dialog.promise.then(function () {}) : dialog.promise;
  }

  function cancel(dialog) {
    return settle(dialog, dialog.kind === "alert" ? undefined : (dialog.kind === "prompt" ? null : false));
  }

  function accept(dialog) {
    if (dialog.kind === "prompt") {
      var value = dialog.input ? dialog.input.value : "";
      if (!dialog.sensitive) value = String(value == null ? "" : value).trim();
      return settle(dialog, value ? value : null);
    }
    if (dialog.kind === "alert") return settle(dialog, undefined);
    return settle(dialog, true);
  }

  function build(options) {
    ensureStyle();
    options = options || {};
    var kind = options.kind || "confirm";
    var title = options.title || (kind === "prompt"
      ? tr("modal-input-title", "Input")
      : (kind === "alert" ? tr("modal-alert-title", "Alert") : tr("modal-confirm-title", "Confirm Action")));
    var backdrop = document.createElement("div");
    backdrop.className = "gb-modal-backdrop";
    backdrop.setAttribute("data-gb-modal", kind);
    var acceptLabel = options.confirmLabel || options.okLabel
      || (kind === "alert" ? tr("modal-accept", "OK") : tr("modal-accept", "OK"));
    var cancelLabel = options.cancelLabel || tr("modal-cancel", "Cancel");
    var id = "gb-modal-" + Date.now().toString(36) + "-" + Math.floor(Math.random() * 1000);
    var role = kind === "alert" ? "alertdialog" : "dialog";
    var sensitive = kind === "prompt" && options.password === true;
    var multiline = kind === "prompt" && options.multiline === true;
    var inputHtml = sensitive
      ? '<input class="gb-modal-input" type="password" autocomplete="current-password" data-gb-modal-input aria-label="' + esc(title) + '" />'
      : kind === "prompt"
      ? (multiline
        ? '<textarea class="gb-modal-input gb-modal-textarea" rows="6" data-gb-modal-input aria-label="' + esc(title) + '">' + esc(options.defaultValue || "") + '</textarea>'
        : '<input class="gb-modal-input" type="text" data-gb-modal-input aria-label="' + esc(title) + '" value="' + esc(options.defaultValue || "") + '" />')
      : "";
    var cancelHtml = kind === "alert" ? "" :
      '<button type="button" class="gb-modal-btn" data-gb-modal-cancel>' + esc(cancelLabel) + "</button>";
    backdrop.innerHTML =
      '<div class="gb-modal" role="' + role + '" aria-modal="true" tabindex="-1" ' +
      'aria-labelledby="' + id + '-title" ' + (kind === "prompt" ? "" : 'aria-describedby="' + id + '-message"') + ">" +
      '<h2 class="gb-modal-title" id="' + id + '-title">' + esc(title) + "</h2>" +
      (options.message ? '<p class="gb-modal-message" id="' + id + '-message">' + esc(options.message) + "</p>" : (kind !== "prompt" ? '<p class="gb-modal-message" id="' + id + '-message"></p>' : "")) +
      inputHtml +
      '<div class="gb-modal-actions">' + cancelHtml +
      '<button type="button" class="gb-modal-btn primary' + (options.destructive ? " danger" : "") + '" data-gb-modal-accept>' +
      esc(acceptLabel) + "</button></div></div>";

    var dialog = {
      kind: kind,
      sensitive: sensitive,
      multiline: multiline,
      backdrop: backdrop,
      root: backdrop.querySelector(".gb-modal"),
      input: backdrop.querySelector("[data-gb-modal-input]"),
      acceptBtn: backdrop.querySelector("[data-gb-modal-accept]"),
      cancelBtn: backdrop.querySelector("[data-gb-modal-cancel]"),
      previousFocus: document.activeElement,
      prefersCancel: options.destructive === true,
      restoreFocus: options.restoreFocus !== false,
      settled: false,
      finish: function (result) {
        if (typeof options.onYes === "function" && result === true) options.onYes();
        else if (typeof options.onNo === "function" && result === false) options.onNo();
        else if (typeof options.onOk === "function" && kind === "prompt") options.onOk(result);
        else if (typeof options.onOk === "function" && kind === "alert") options.onOk(result);
        if (typeof options.onDone === "function") options.onDone(result);
      },
    };
    dialog.promise = new Promise(function (resolve) {
      dialog.resolve = resolve;
    });
    var finish = dialog.finish;
    dialog.finish = function (result) {
      finish(result);
      dialog.resolve(result);
    };

    dialog.acceptBtn.addEventListener("click", function () { accept(dialog); });
    if (dialog.cancelBtn) dialog.cancelBtn.addEventListener("click", function () { cancel(dialog); });
    if (dialog.input) {
      dialog.input.addEventListener("keydown", function (event) {
        if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(event, { dialog: true, editor: true })) return;
        if (event.key === "Enter") {
          if (dialog.multiline && !(event.ctrlKey || event.metaKey)) return;
          event.preventDefault();
          accept(dialog);
        }
      });
    }
    backdrop.addEventListener("mousedown", function (event) {
      if (event.target === backdrop && kind !== "alert") cancel(dialog);
    });
    var onKeydown = function (event) {
      if (activeDialog !== dialog) return;
      // Only the prompt's own input may dismiss it while editing text.
      var promptEscape = event.key === "Escape" && dialog.input && event.target === dialog.input;
      if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(event, { dialog: true, editor: !!promptEscape })) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        cancel(dialog);
        return;
      }
      if (event.key === "Enter") {
        var target = event.target;
        var isButton = target && target.tagName === "BUTTON";
        if (isButton) return;
        if (dialog.multiline && !(event.ctrlKey || event.metaKey)) return;
        event.preventDefault();
        accept(dialog);
        return;
      }
      if (event.key !== "Tab") return;
      var items = focusables(dialog.root);
      if (!items.length) { event.preventDefault(); dialog.root.focus(); return; }
      var first = items[0];
      var last = items[items.length - 1];
      if (event.shiftKey && (target === first || !dialog.root.contains(target))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (target === last || !dialog.root.contains(target))) {
        event.preventDefault();
        first.focus();
      }
    };
    dialog.onKeydown = onKeydown;
    document.addEventListener("keydown", onKeydown, true);
    return dialog;
  }

  function open(options) {
    if (options?.signal?.aborted) return Promise.resolve(null);
    if (!document || !document.body) {
      if (options?.password) return Promise.resolve(null);
      var label = (options && (options.message || options.title)) || "";
      if (options && options.kind === "prompt") return Promise.resolve(globalThis.prompt(label, options.defaultValue || ""));
      if (options && options.kind === "alert") { globalThis.alert(label); return Promise.resolve(); }
      return Promise.resolve(globalThis.confirm(label));
    }
    var dialog = build(options);
    if (options?.signal) {
      var abort = function () { cancel(dialog); };
      options.signal.addEventListener("abort", abort, { once: true });
      dialog.unbindAbort = function () { options.signal.removeEventListener("abort", abort); };
    }
    pending.push(dialog);
    showNext();
    return dialog.promise;
  }

  function normalizeTitle(title, defaultKey, defaultText) {
    if (typeof title === "string" && title) return title;
    if (title && typeof title === "object" && title.title) return title.title;
    return tr(defaultKey, defaultText);
  }

  function confirm(message, title, onYes, onNo) {
    var options = { kind: "confirm", message: String(message == null ? "" : message), destructive: true };
    if (typeof title === "function") { onNo = onYes; onYes = title; title = null; }
    if (title && typeof title === "object") {
      Object.keys(title).forEach(function (key) { options[key] = title[key]; });
      if (options.onYes) onYes = options.onYes;
      if (options.onNo) onNo = options.onNo;
    } else {
      options.title = normalizeTitle(title, "modal-confirm-title", "Confirm Action");
    }
    options.onYes = typeof onYes === "function" ? onYes : null;
    options.onNo = typeof onNo === "function" ? onNo : null;
    if (options.destructive === undefined) options.destructive = true;
    return open(options);
  }

  function prompt(message, defaultValue, title, onOk) {
    var options = { kind: "prompt", message: String(message == null ? "" : message), defaultValue: "" };
    if (typeof defaultValue === "function") { onOk = defaultValue; defaultValue = ""; }
    else if (defaultValue && typeof defaultValue === "object") {
      Object.keys(defaultValue).forEach(function (key) { options[key] = defaultValue[key]; });
      defaultValue = options.defaultValue || "";
    } else if (typeof title === "function") { onOk = title; title = null; }
    if (title && typeof title === "object") {
      Object.keys(title).forEach(function (key) { options[key] = title[key]; });
      if (options.onOk) onOk = options.onOk;
    }
    options.title = normalizeTitle(title && typeof title === "string" ? title : options.title, "modal-input-title", "Input");
    options.defaultValue = String(defaultValue == null ? "" : defaultValue);
    if (!options.onOk) options.onOk = typeof onOk === "function" ? onOk : null;
    return open(options);
  }

  function alert(message, title, onOk) {
    var options = { kind: "alert", message: String(message == null ? "" : message) };
    if (typeof title === "function") { onOk = title; title = null; }
    if (title && typeof title === "object") {
      Object.keys(title).forEach(function (key) { options[key] = title[key]; });
      if (options.onOk) onOk = options.onOk;
    }
    options.title = normalizeTitle(title && typeof title === "string" ? title : options.title, "modal-alert-title", "Alert");
    if (!options.onOk) options.onOk = typeof onOk === "function" ? onOk : null;
    return open(options);
  }

  function close(result) {
    if (!activeDialog) return;
    if (activeDialog.kind === "alert" && result === undefined) {
      settle(activeDialog, true);
      return;
    }
    settle(activeDialog, result === undefined ? null : result);
  }

  return {
    alert: alert,
    confirm: confirm,
    prompt: prompt,
    password: function (message, title, signal) {
      return prompt(message, { password: true, title: title, signal: signal });
    },
    open: open,
    close: close,
    isOpen: function () { return !!activeDialog; },
    get active() { return activePromise; },
  };
})();

window.GBModal = GBModal;
window.GBSuiteModal = GBModal;
window.GBModalHelper = GBModal;
