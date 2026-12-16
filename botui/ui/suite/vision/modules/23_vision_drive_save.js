/* #4003 — Vision → Drive: mount the reviewed-result save on a Vision window.
 *
 * Self-mounted so the shared renderer stays untouched: it adds "Save result to
 * Drive" to the window that owns the rendered result, reads that window's
 * record (never a sibling window's), and hands the snapshot to the dialog.
 * The dialog owns the chosen run, format, destination and filename; this file
 * owns opening/closing and the single save attempt with its retry outcome.
 */
(function (window, document) {
  "use strict";

  var F = window.GBVisionDriveFormat;
  var C = window.GBVisionDriveCore;
  var Dialog = window.GBVisionDriveDialog;
  var transport = window.GBVisionDriveTransport;
  var DIALOG = "vision-drive-save";
  var mounted = new WeakSet();

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? "" : String(text);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function parseRecord(root) {
    var pre = root.querySelector("#resultsBody details.vision-raw pre");
    var record = null;
    if (pre) {
      try { record = JSON.parse(pre.textContent || ""); } catch (error) { record = null; }
    }
    if (!record) return null;
    var area = root.querySelector("#visionRecognizedText");
    if (area) {
      record.text = area.getAttribute("data-original-text") || area.value || "";
    }
    if (!record.parameters || !record.parameters.filename) {
      record.parameters = Object.assign({}, record.parameters || {}, {
        filename: F.sourceName(record)
      });
    }
    return record;
  }

  function restoreFocus(target) {
    if (!target || !target.element || !target.element.focus) return;
    try {
      target.element.focus({ preventScroll: true });
      if (typeof target.element.setSelectionRange === "function" && target.start != null) {
        target.element.setSelectionRange(target.start, target.end);
      }
    } catch (error) { void error; }
  }

  function close(root, restore) {
    var overlay = root.querySelector("#" + DIALOG);
    if (overlay) overlay.remove();
    restoreFocus(restore);
  }

  function notify(root, message, tone) {
    var toast = root.querySelector("#toast");
    if (!toast) return;
    toast.textContent = message;
    toast.className = "toast " + (tone || "success") + " show";
    window.setTimeout(function () { toast.classList.remove("show"); }, 3000);
  }

  function runSave(ctx) {
    if (!ctx.session || !ctx.session.output || ctx.save.disabled) return;
    ctx.save.disabled = true;
    Dialog.setStatus(ctx.status, t("vision-drive-saving", "Saving to Drive…"), "busy");
    C.save(ctx.session, transport).then(function (session) {
      if (session.state === "saved") {
        C.openSaved(session.receipt, transport).then(function (opened) {
          if (!ctx.overlay.isConnected) {
            notify(ctx.root, t("vision-drive-saved", "Saved {file}", {
              file: session.receipt.fileName
            }), "success");
            return;
          }
          Dialog.setStatus(ctx.status, "", "info");
          Dialog.showReceipt(ctx, opened);
        }).catch(function () {
          if (ctx.overlay.isConnected) Dialog.showReceipt(ctx, null);
        });
        return;
      }
      ctx.save.disabled = false;
      ctx.save.textContent = t("vision-drive-retry", "Retry save");
      if (session.state === "uncertain") {
        if (!ctx.overlay.isConnected) {
          notify(ctx.root, t("vision-drive-uncertain",
            "The save was not confirmed. Retry checks the folder first, so it will not duplicate the file."),
            "warning");
          return;
        }
        Dialog.setStatus(ctx.status, t("vision-drive-uncertain",
          "The save was not confirmed. Retry checks the folder first, so it will not duplicate the file."),
          "warn");
        return;
      }
      var message = session.error === "HTTP 403"
        ? t("vision-drive-denied", "This folder does not allow writing.")
        : session.error === "HTTP 507"
          ? t("vision-drive-no-space", "There is not enough space in this folder.")
          : t("vision-drive-save-failed", "Could not save: {error}", { error: session.error });
      if (ctx.overlay.isConnected) Dialog.setStatus(ctx.status, message, "error");
    });
  }

  function open(root) {
    var record = parseRecord(root);
    if (!record || !F || !C || !Dialog || !transport) return;
    var existing = root.querySelector("#" + DIALOG);
    if (existing) existing.remove();
    var active = document.activeElement;
    var restore = {
      element: active && root.contains(active) ? active : root.querySelector("#visionRecognizedText"),
      start: active && active.selectionStart != null ? active.selectionStart : null,
      end: active && active.selectionEnd != null ? active.selectionEnd : null
    };
    var ctx = Dialog.build({
      root: root,
      record: record,
      onClose: function () { close(root, restore); },
      onSave: runSave
    });
    var heading = root.querySelector("#visionDriveTitle");
    if (heading) heading.focus({ preventScroll: false });
    return ctx;
  }

  function ensureButton(root, body) {
    var actions = root.querySelector(".results-actions");
    if (!actions) return;
    var button = actions.querySelector("#btnSaveToDrive");
    if (!button) {
      button = el("button", "btn btn-sm", t("vision-drive-save-action", "Save result to Drive"));
      button.type = "button";
      button.id = "btnSaveToDrive";
      button.setAttribute("data-i18n", "vision-drive-save-action");
      button.addEventListener("click", function () { open(root); });
      actions.insertBefore(button, actions.firstChild);
    }
    var hasRecord = body && body.querySelector("details.vision-raw pre");
    button.disabled = !hasRecord;
    button.setAttribute("aria-disabled", hasRecord ? "false" : "true");
  }

  function ensureStyle() {
    if (document.getElementById("visionDriveSaveStyle")) return;
    var link = document.createElement("link");
    link.id = "visionDriveSaveStyle";
    link.rel = "stylesheet";
    link.href = "/suite/vision/vision-drive-save.css?v=1";
    (document.head || document.body).appendChild(link);
  }

  function mount(root) {
    if (!root || mounted.has(root)) return;
    mounted.add(root);
    var body = root.querySelector("#resultsBody");
    ensureButton(root, body);
    if (!body || typeof window.MutationObserver !== "function") return;
    var observer = new window.MutationObserver(function () { ensureButton(root, body); });
    observer.observe(body, { childList: true, subtree: true });
  }

  function boot() {
    ensureStyle();
    Array.prototype.forEach.call(document.querySelectorAll('[data-gb-app="vision"]'), mount);
  }

  window.GBVisionDriveSave = { open: open, mount: mount, transport: transport, boot: boot };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window, document);
