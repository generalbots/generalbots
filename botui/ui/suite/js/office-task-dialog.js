"use strict";
/*
 * #3799 — shared task dialog behaviour for Docs, Sheets, Slides and Mail.
 *
 * A generic confirm() cannot say which file is at risk, which action is
 * dangerous or whether a save is still running. Callers keep the task; this
 * shell supplies the accessible name/description, scrolling body, validation
 * region, persistent actions, top-layer presentation and focus handling.
 *
 *   GBOfficeTaskDialog.open({
 *     id, title, description, details,
 *     fields: [{ name, label, type, value, placeholder, hint, required }],
 *     validate(values, api) -> message | { field: message } | Promise,
 *     confirmLabel, cancelLabel, busyLabel, destructive,
 *     onConfirm(values, api) -> Promise|value (false keeps the dialog open),
 *     errorMessage, mount, restoreFocus
 *   }) -> Promise<{ confirmed, values } | null>
 *
 * Escape, backdrop, Cancel and the × dismiss without confirming; a destructive
 * task starts focused on Cancel; Tab is trapped; focus returns to the trigger.
 * The primary action is disabled and aria-busy while an async validation or
 * onConfirm runs, and entered values survive a failure.
 */
var GBOfficeTaskDialog = window.GBOfficeTaskDialog || (function () {
  var Fields = window.GBOfficeTaskDialogFields;
  var sequence = 0;
  var stack = [];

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

  function element(tag, className, parent) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (parent) parent.appendChild(node);
    return node;
  }

  function focusables(root) {
    var nodes = root.querySelectorAll("button, input, select, textarea, [tabindex]");
    var out = [];
    for (var i = 0; i < nodes.length; i += 1) {
      var node = nodes[i];
      if (node.disabled || node.hidden) continue;
      if (node.getAttribute && node.getAttribute("tabindex") === "-1") continue;
      out.push(node);
    }
    return out;
  }

  function topmost() { return stack[stack.length - 1] || null; }
  function removeNode(node) { if (node && node.parentNode) node.parentNode.removeChild(node); }

  function settle(dialog, result) {
    if (!dialog || dialog.settled) return;
    dialog.settled = true;
    dialog.busy = false;
    try {
      if (dialog.root && dialog.root.open && typeof dialog.root.close === "function") {
        dialog.root.close();
      }
    } catch (error) {
      /* exiting the top layer is best effort */
    }
    removeNode(dialog.layer || dialog.root);
    var index = stack.indexOf(dialog);
    if (index >= 0) stack.splice(index, 1);
    var previous = dialog.previousFocus;
    if (dialog.options.restoreFocus !== false && previous &&
        document.contains(previous) && typeof previous.focus === "function") {
      try { previous.focus(); } catch (error) { /* focus restoration is best effort */ }
    }
    dialog.resolve(result);
  }

  function setStatus(dialog, message) {
    if (!dialog.status) return;
    dialog.status.textContent = message || "";
    dialog.status.hidden = !message;
  }

  function setBusy(dialog, busy, label) {
    dialog.busy = !!busy;
    if (dialog.root.setAttribute) dialog.root.setAttribute("aria-busy", busy ? "true" : "false");
    if (dialog.primaryBtn) {
      dialog.primaryBtn.disabled = !!busy;
      dialog.primaryBtn.textContent = busy
        ? (label || dialog.options.busyLabel || tr("office-task-working", "Working…"))
        : dialog.confirmLabel;
    }
    if (dialog.cancelBtn) dialog.cancelBtn.disabled = !!busy;
    if (dialog.closeBtn) dialog.closeBtn.disabled = !!busy;
  }

  function requestClose(dialog) {
    if (!dialog || dialog.busy || dialog.settled) return;
    settle(dialog, null);
  }

  function acceptDialog(dialog, values) {
    var handler = dialog.options.onConfirm;
    if (typeof handler !== "function") {
      settle(dialog, { confirmed: true, values: values });
      return;
    }
    setBusy(dialog, true, dialog.options.busyLabel);
    var outcome;
    try {
      outcome = handler(values, dialog.api);
    } catch (error) {
      setBusy(dialog, false);
      setStatus(dialog, dialog.options.errorMessage
        || tr("error-unexpected", "An unexpected error occurred. Please try again."));
      return;
    }
    Promise.resolve(outcome).then(function (result) {
      if (dialog.settled) return;
      if (result === false) {
        setBusy(dialog, false);
        return;
      }
      settle(dialog, { confirmed: true, values: values });
    }, function () {
      if (dialog.settled) return;
      setBusy(dialog, false);
      setStatus(dialog, dialog.options.errorMessage
        || tr("error-unexpected", "An unexpected error occurred. Please try again."));
    });
  }

  function submit(dialog) {
    if (!dialog || dialog.busy || dialog.settled) return;
    var values = Fields.readValues(dialog);
    Fields.clearAll(dialog);
    var validation;
    try {
      validation = typeof dialog.options.validate === "function"
        ? dialog.options.validate(values, dialog.api)
        : null;
    } catch (error) {
      setStatus(dialog, dialog.options.errorMessage
        || tr("error-unexpected", "An unexpected error occurred. Please try again."));
      return;
    }
    if (validation && typeof validation.then === "function") {
      setBusy(dialog, true, dialog.options.busyLabel);
      Promise.resolve(validation).then(function (result) {
        if (dialog.settled) return;
        setBusy(dialog, false);
        if (result) {
          Fields.showFailure(dialog, result);
          return;
        }
        acceptDialog(dialog, values);
      }, function () {
        if (dialog.settled) return;
        setBusy(dialog, false);
        setStatus(dialog, dialog.options.errorMessage
          || tr("error-unexpected", "An unexpected error occurred. Please try again."));
      });
      return;
    }
    if (validation) {
      Fields.showFailure(dialog, validation);
      return;
    }
    acceptDialog(dialog, values);
  }

  function trapKey(dialog, event) {
    if (!event || topmost() !== dialog) return;
    if (window.GBKeyboard && typeof window.GBKeyboard.commandAllowed === "function" &&
        !window.GBKeyboard.commandAllowed(event, { dialog: true })) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      requestClose(dialog);
      return;
    }
    if (event.key === "Enter") {
      var target = event.target;
      if (target && (target.tagName === "BUTTON" || target.tagName === "TEXTAREA")) return;
      event.preventDefault();
      submit(dialog);
      return;
    }
    if (event.key !== "Tab") return;
    var items = focusables(dialog.root);
    if (!items.length) {
      event.preventDefault();
      dialog.root.focus();
      return;
    }
    var first = items[0];
    var last = items[items.length - 1];
    var current = event.target || document.activeElement;
    if (event.shiftKey && (current === first || !dialog.root.contains(current))) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (current === last || !dialog.root.contains(current))) {
      event.preventDefault();
      first.focus();
    }
  }

  function build(options) {
    var base = options.id ? String(options.id).replace(/[^a-zA-Z0-9_-]/g, "-") : "office-task";
    var id = base + "-" + (++sequence).toString(36) + "-" + Date.now().toString(36);
    var titleId = id + "-title";
    var descriptionId = id + "-description";
    var root = document.createElement("dialog");
    root.className = "office-task";
    root.id = id;
    root.setAttribute("role", "dialog");
    root.setAttribute("aria-modal", "true");
    root.setAttribute("aria-labelledby", titleId);
    if (options.description) root.setAttribute("aria-describedby", descriptionId);
    root.setAttribute("tabindex", "-1");

    var header = element("header", "office-task__header", root);
    var title = element("h2", "office-task__title", header);
    title.id = titleId;
    title.textContent = String(options.title || tr("modal-confirm-title", "Confirm Action"));
    var closeBtn = element("button", "office-task__close", header);
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", tr("window-close", "Close"));
    closeBtn.textContent = "\u00d7";

    var body = element("section", "office-task__body", root);
    if (options.description) {
      var description = element("p", "office-task__description", body);
      description.id = descriptionId;
      description.textContent = String(options.description);
    }
    if (options.details && options.details.text) {
      var details = element("details", "office-task__details", body);
      var summary = element("summary", "", details);
      summary.textContent = String(options.details.summary || tr("modal-details", "Technical details"));
      var detailText = element("p", "", details);
      detailText.textContent = String(options.details.text);
    }

    var fields = Fields.build(id, body, options);
    var status = element("p", "office-task__status", body);
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.hidden = true;

    var footer = element("footer", "office-task__footer", root);
    var cancelBtn = null;
    if (options.cancelLabel !== null) {
      cancelBtn = element("button", "office-task__cancel", footer);
      cancelBtn.type = "button";
      cancelBtn.textContent = String(options.cancelLabel || tr("modal-cancel", "Cancel"));
    }
    var primaryBtn = element("button", "office-task__primary", footer);
    primaryBtn.type = "button";
    if (options.destructive) primaryBtn.classList.add("office-task__primary--danger");
    var confirmLabel = String(options.confirmLabel || tr("modal-accept", "OK"));
    primaryBtn.textContent = confirmLabel;

    var dialog = {
      options: options,
      root: root,
      layer: null,
      fields: fields,
      status: status,
      closeBtn: closeBtn,
      cancelBtn: cancelBtn,
      primaryBtn: primaryBtn,
      confirmLabel: confirmLabel,
      previousFocus: document.activeElement,
      busy: false,
      settled: false,
    };
    dialog.promise = new Promise(function (resolve) { dialog.resolve = resolve; });
    dialog.api = {
      dialog: root,
      values: function () { return Fields.readValues(dialog); },
      setBusy: function (busy, label) { setBusy(dialog, busy, label); },
      setError: function (message) { setStatus(dialog, message); },
      close: function (result) { settle(dialog, result); },
    };

    closeBtn.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      requestClose(dialog);
    });
    if (cancelBtn) {
      cancelBtn.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        requestClose(dialog);
      });
    }
    primaryBtn.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      submit(dialog);
    });
    fields.forEach(function (entry) {
      entry.input.addEventListener("input", function () {
        Fields.clearField(dialog, entry);
        setStatus(dialog, "");
      });
    });
    root.addEventListener("keydown", function (event) { trapKey(dialog, event); }, true);
    root.addEventListener("click", function (event) {
      if (event && event.target === root) requestClose(dialog);
    });
    root.addEventListener("cancel", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      requestClose(dialog);
    });

    var host = options.mount || document.body;
    var native = typeof root.showModal === "function";
    if (native) {
      host.appendChild(root);
      try {
        root.showModal();
      } catch (error) {
        native = false;
        removeNode(root);
      }
    }
    if (!native) {
      dialog.layer = element("div", "office-task-layer");
      dialog.layer.appendChild(root);
      host.appendChild(dialog.layer);
      root.setAttribute("open", "");
      dialog.layer.addEventListener("mousedown", function (event) {
        if (event && event.target === dialog.layer) requestClose(dialog);
      });
    }

    var target = options.destructive && cancelBtn
      ? cancelBtn
      : (fields[0] ? fields[0].input : primaryBtn);
    try { target.focus(); } catch (error) { /* initial focus is best effort */ }
    return dialog;
  }

  function open(options) {
    options = options || {};
    if (!document || !document.body) return Promise.resolve(null);
    if (window.GBOfficeTaskDialogStyle) window.GBOfficeTaskDialogStyle.ensureStyle();
    var dialog = build(options);
    stack.push(dialog);
    return dialog.promise;
  }

  function close(result) {
    var dialog = topmost();
    if (dialog) settle(dialog, result === undefined ? null : result);
  }

  return {
    open: open,
    close: close,
    isOpen: function () { return stack.length > 0; },
    get active() { return topmost(); },
  };
})();

window.GBOfficeTaskDialog = GBOfficeTaskDialog;
