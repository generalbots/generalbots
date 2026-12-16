/* #4003 — Vision → Drive: the reviewed-result dialog.
 *
 * Shows the chosen run, the original versus reviewed text, the format, the
 * destination and the filename before any write. The receipt offers reopening
 * the exact saved bytes and revealing the folder. Compact layouts stack the
 * comparison and keep every action at 44 px.
 */
(function (window, document) {
  "use strict";

  var F = window.GBVisionDriveFormat;
  var C = window.GBVisionDriveCore;
  var transport = window.GBVisionDriveTransport;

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

  function add(parent) {
    for (var index = 1; index < arguments.length; index += 1) {
      parent.appendChild(arguments[index]);
    }
    return parent;
  }

  function formatLabel(format) {
    var labels = {
      txt: ["vision-drive-format-text", "Plain text (.txt)"],
      md: ["vision-drive-format-markdown", "Markdown (.md)"],
      json: ["vision-drive-format-json", "JSON (.json)"]
    };
    var entry = labels[format] || labels.txt;
    return t(entry[0], entry[1]);
  }

  function setStatus(node, text, tone) {
    if (!node) return;
    node.textContent = text || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function build(options) {
    var root = options.root;
    var record = options.record;
    var onClose = options.onClose;
    var overlay = el("div");
    overlay.id = "vision-drive-save";
    overlay.className = "vision-drive-overlay";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-labelledby", "visionDriveTitle");

    var panel = el("div", "vision-drive-panel");
    var head = el("div", "vision-drive-head");
    var title = el("h2", "vision-drive-title", t("vision-drive-save-title", "Save result to Drive"));
    title.id = "visionDriveTitle";
    title.tabIndex = -1;
    var back = el("button", "btn btn-sm", t("vision-drive-back", "Back to result"));
    back.type = "button";
    back.id = "visionDriveBack";
    back.addEventListener("click", onClose);
    add(head, title, back);

    var run = el("p", "vision-drive-run");
    var runId = record.id != null ? String(record.id) : t("vision-evidence-unavailable", "Not recorded");
    run.textContent = t("vision-drive-save-run", "Run {run} · {kind} · {status}", {
      run: runId.slice(0, 16), kind: record.kind || "", status: record.status || ""
    });

    var compare = el("div", "vision-drive-compare");
    var originalBox = el("section", "vision-drive-box");
    originalBox.appendChild(el("h3", "vision-drive-label", t("vision-drive-original", "Original result")));
    var original = el("pre", "vision-drive-original",
      F.textOf(record) || t("vision-drive-empty-text", "There is no reviewed text to save."));
    original.tabIndex = 0;
    original.setAttribute("aria-label", t("vision-drive-original", "Original result"));
    originalBox.appendChild(original);

    var reviewedBox = el("section", "vision-drive-box");
    reviewedBox.appendChild(el("h3", "vision-drive-label", t("vision-drive-reviewed", "Reviewed result")));
    var reviewed = el("textarea", "vision-drive-reviewed");
    reviewed.id = "visionDriveReviewed";
    reviewed.setAttribute("rows", "10");
    reviewed.setAttribute("aria-label", t("vision-drive-reviewed", "Reviewed result"));
    var live = root.querySelector("#visionRecognizedText");
    reviewed.value = live && typeof live.value === "string" && live.value
      ? live.value : F.reviewedText(record, null);
    reviewedBox.appendChild(reviewed);
    add(compare, originalBox, reviewedBox);

    var form = el("div", "vision-drive-form");
    var formatGroup = el("label", "vision-drive-field");
    formatGroup.appendChild(el("span", "vision-drive-label", t("vision-drive-format", "Format")));
    var format = el("select");
    format.id = "visionDriveFormat";
    var available = F.formatsFor(record);
    available.forEach(function (value) {
      var option = el("option", null, formatLabel(value));
      option.value = value;
      format.appendChild(option);
    });
    format.value = available[0] || "json";
    formatGroup.appendChild(format);

    var folderGroup = el("label", "vision-drive-field");
    folderGroup.appendChild(el("span", "vision-drive-label", t("vision-drive-destination", "Destination")));
    var folder = el("select");
    folder.id = "visionDriveFolder";
    var rootOption = el("option", null, t("vision-drive-folder-root", "My files"));
    rootOption.value = "";
    folder.appendChild(rootOption);
    folderGroup.appendChild(folder);

    var nameGroup = el("label", "vision-drive-field");
    nameGroup.appendChild(el("span", "vision-drive-label", t("vision-drive-filename", "Filename")));
    var name = el("input", "vision-drive-name");
    name.id = "visionDriveFileName";
    name.type = "text";
    name.autocomplete = "off";
    name.value = F.uniqueFileName(record,
      F.FORMATS[F.formatsFor(record)[0] || "json"].extension, [], null);
    nameGroup.appendChild(name);
    add(form, formatGroup, folderGroup, nameGroup);

    var summary = el("p", "vision-drive-summary");
    summary.id = "visionDriveSummary";
    summary.setAttribute("role", "status");
    summary.setAttribute("aria-live", "polite");

    var status = el("p", "vision-drive-status");
    status.id = "visionDriveStatus";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    var actions = el("div", "vision-drive-actions");
    var cancel = el("button", "btn", t("vision-drive-cancel", "Cancel"));
    cancel.type = "button";
    cancel.id = "visionDriveCancel";
    cancel.addEventListener("click", onClose);
    var save = el("button", "btn btn-primary", t("vision-drive-save", "Save to Drive"));
    save.type = "button";
    save.id = "visionDriveConfirm";
    add(actions, cancel, save);

    var receipt = el("div", "vision-drive-receipt");
    receipt.id = "visionDriveReceipt";
    receipt.hidden = true;
    receipt.setAttribute("role", "status");
    receipt.setAttribute("aria-live", "polite");

    add(panel, head, run, compare, form, summary, status, actions, receipt);
    overlay.appendChild(panel);
    root.appendChild(overlay);

    var ctx = {
      record: record, overlay: overlay, panel: panel, root: root,
      reviewed: reviewed, format: format, folder: folder, name: name,
      summary: summary, status: status, receipt: receipt, save: save, cancel: cancel,
      session: null, listing: null, listingToken: 0, foldersLoaded: false
    };

    overlay.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== "Tab") return;
      var focusable = Array.prototype.slice.call(panel.querySelectorAll(
        "button:not([disabled]), input, select, textarea, pre[tabindex]"))
        .filter(function (node) { return !node.hidden; });
      if (!focusable.length) return;
      var first = focusable[0];
      var last = focusable[focusable.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    });
    reviewed.addEventListener("input", function () { refreshSummary(ctx); });
    format.addEventListener("change", function () {
      ctx.name.value = F.withExtension(ctx.name.value || F.sourceName(record) + " - reviewed",
        F.FORMATS[ctx.format.value].extension);
      refreshSummary(ctx);
    });
    folder.addEventListener("change", function () { loadNames(ctx); });
    name.addEventListener("input", function () { refreshSummary(ctx); });
    save.addEventListener("click", function () { options.onSave(ctx); });

    loadFolders(ctx);
    refreshSummary(ctx);
    return ctx;
  }

  function folderNames(items) {
    return (Array.isArray(items) ? items : []).filter(function (item) {
      return item && item.is_dir && item.path;
    }).map(function (item) { return String(item.path); });
  }

  function loadFolders(ctx) {
    if (!ctx.listing) {
      ctx.listing = transport.list("").then(folderNames).catch(function () { return []; });
    }
    var token = ctx.listingToken;
    ctx.listing.then(function (folders) {
      if (token !== ctx.listingToken || !ctx.overlay.isConnected || ctx.foldersLoaded) return;
      ctx.foldersLoaded = true;
      folders.forEach(function (pathValue) {
        var option = el("option", null, pathValue);
        option.value = pathValue;
        ctx.folder.appendChild(option);
      });
      ctx.folder.value = folders.indexOf("output/vision") >= 0 ? "output/vision" : "";
      loadNames(ctx);
    });
  }

  function loadNames(ctx) {
    var folder = ctx.folder.value;
    var token = ++ctx.listingToken;
    transport.list(folder).then(function (items) {
      return (Array.isArray(items) ? items : []).filter(function (item) {
        return item && !item.is_dir && item.name;
      }).map(function (item) { return item.name; });
    }).catch(function () { return []; }).then(function (names) {
      if (token !== ctx.listingToken || !ctx.overlay.isConnected) return;
      var extension = F.FORMATS[ctx.format.value].extension;
      ctx.name.value = F.uniqueFileName(ctx.record, extension, names, null);
      refreshSummary(ctx);
    });
  }

  function refreshSummary(ctx) {
    var draft = C.createSession(ctx.record, {
      folder: ctx.folder.value,
      fileName: ctx.name.value,
      format: ctx.format.value,
      reviewedText: ctx.reviewed.value
    });
    ctx.session = draft;
    var ok = draft.output != null;
    ctx.save.disabled = !ok;
    if (!ok) {
      setStatus(ctx.status, draft.error === "empty_text" || draft.error === "unsupported_format"
        ? t("vision-drive-empty-text", "There is no reviewed text to save.")
        : t("vision-drive-failed", "Could not prepare the save: {error}", { error: draft.error }),
        "error");
      return;
    }
    var snapshot = draft.output.snapshot;
    setStatus(ctx.status, "", "info");
    setStatus(ctx.summary, t("vision-drive-save-summary",
      "Run {run} · revision {revision} · {format} · {folder} · {file}", {
        run: (snapshot.runId || "—").slice(0, 12),
        revision: String(snapshot.revision || "").slice(0, 8),
        format: formatLabel(snapshot.format),
        folder: snapshot.folder || t("vision-drive-folder-root", "My files"),
        file: draft.output.fileName
      }), "info");
  }

  function showReceipt(ctx, opened) {
    var receipt = ctx.session.receipt;
    ctx.save.hidden = true;
    ctx.cancel.textContent = t("vision-drive-close", "Close");
    ctx.receipt.hidden = false;
    while (ctx.receipt.firstChild) ctx.receipt.removeChild(ctx.receipt.firstChild);
    var heading = el("h3", "vision-drive-receipt-title",
      t("vision-drive-saved", "Saved {file}", { file: receipt.fileName }));
    var facts = el("p", "vision-drive-receipt-facts", [
      receipt.folder || t("vision-drive-folder-root", "My files"),
      opened && opened.version
        ? t("vision-drive-saved-version", "version {version}", { version: opened.version }) : "",
      ctx.session.recovery === "adopted"
        ? t("vision-drive-recovered", "Confirmed the earlier write; nothing was duplicated.") : ""
    ].filter(Boolean).join(" · "));
    var open = el("button", "btn btn-sm", t("vision-drive-open", "Open saved file"));
    open.type = "button";
    open.addEventListener("click", function () {
      C.openSaved(receipt, transport).then(function (result) {
        if (!result.ok) {
          setStatus(ctx.status, t("vision-drive-open-failed",
            "Could not reopen the saved file: {error}", { error: result.error }), "error");
          return;
        }
        var existing = ctx.receipt.querySelector("#visionDriveReopened");
        if (existing) existing.remove();
        var reopened = el("pre", "vision-drive-reopened", result.text || "");
        reopened.id = "visionDriveReopened";
        reopened.tabIndex = 0;
        ctx.receipt.appendChild(reopened);
        setStatus(ctx.status, t("vision-drive-open-verified",
          "Reopened {file} in {folder} · {version}", {
            file: result.receipt.fileName,
            folder: result.receipt.folder || t("vision-drive-folder-root", "My files"),
            version: result.version || "—"
          }), "ok");
      });
    });
    var show = el("button", "btn btn-sm", t("vision-drive-show-folder", "Show in folder"));
    show.type = "button";
    show.addEventListener("click", function () {
      var detail = { folder: receipt.folder, path: receipt.path, file: receipt.fileName };
      var handled = false;
      try {
        handled = window.dispatchEvent(new CustomEvent("gb:drive-reveal", {
          detail: detail, cancelable: true
        })) === false;
      } catch (error) { handled = false; }
      if (!handled && window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
        window.WindowManager.openDeepLink("drive", { path: receipt.folder });
        handled = true;
      }
      if (!handled) {
        setStatus(ctx.status, t("vision-drive-folder-path", "Folder: {folder}", {
          folder: receipt.folder || t("vision-drive-folder-root", "My files")
        }), "info");
      }
    });
    add(ctx.receipt, heading, facts, open, show);
  }

  window.GBVisionDriveDialog = {
    build: build,
    showReceipt: showReceipt,
    setStatus: setStatus
  };
})(window, document);
