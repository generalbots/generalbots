"use strict";

/*
 * #4661 — Drive preview cards.
 *
 * Preview dispatch is driven by the versioned format registry and the
 * bounded metadata extractor in 08_format_registry.js. Every file gets a
 * metadata panel (format identity, MIME, detection confidence, SHA-256 when
 * available, category facts, explicit status code). Renderers only run when
 * the registry says the browser can safely render the format; otherwise the
 * card explains why there is no preview and keeps Download/Open actions.
 */

var PREVIEW_IMAGE_EXT = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "svg"];
var PREVIEW_VIDEO_EXT = ["mp4", "webm", "mov", "m4v", "mkv", "avi", "ogv"];
var PREVIEW_AUDIO_EXT = ["mp3", "wav", "ogg", "oga", "m4a", "flac"];
var PREVIEW_TEXT_EXT = [
  "txt", "md", "markdown", "csv", "tsv", "json", "xml", "log", "out", "err",
  "yml", "yaml", "toml", "js", "mjs", "cjs", "jsx", "ts", "tsx", "py", "rs",
  "go", "java", "c", "cpp", "h", "hpp", "html", "htm", "css", "scss", "bas",
  "sql", "sh", "bash", "bat", "ini", "cfg", "conf"
];

var previewShellObjectUrl = null;
var previewShellKeyHandler = null;


function closeDrivePreview() {
  var modal = document.getElementById("preview-modal");
  if (modal) modal.remove();
  var paneRoot = document.querySelector(".drive-container.gb-panes");
  if (paneRoot) paneRoot.classList.remove("is-detail-open");
  if (previewShellObjectUrl) {
    URL.revokeObjectURL(previewShellObjectUrl);
    previewShellObjectUrl = null;
  }
  if (previewShellKeyHandler) {
    document.removeEventListener("keydown", previewShellKeyHandler);
    previewShellKeyHandler = null;
  }
}

document.addEventListener("gbpane:close", function (event) {
  if (event.target && event.target.classList && event.target.classList.contains("drive-container")) {
    closeDrivePreview();
  }
});

function drivePreviewOpenAction(path, bucket) {
  if (typeof openFile === "function") {
    openFile(path, bucket || (typeof getEffectiveBucket === "function" ? getEffectiveBucket() : ""));
    return true;
  }
  return false;
}

function drivePreviewAriaLabel(title) {
  var name = String(title === undefined || title === null ? "" : title).trim() || "file";
  var label = drivePreviewT("drive-format-preview-of", "Preview of { $name }", { name: name });
  // #4661 — keep a separator even if a catalogue value dropped the space
  // before a trailing filename placeholder ("Preview of<file>").
  if (name && label.slice(-name.length) === name) {
    var prefix = label.slice(0, label.length - name.length);
    if (/[A-Za-z\u00C0-\u024F0-9]$/.test(prefix)) label = prefix + " " + name;
  }
  if (!label || label === name) label = "Preview of " + name;
  return label;
}

function openDrivePreviewShell(options) {
  var opts = options || {};
  var title = opts.title || "Preview";
  var registry = window.DriveFormatRegistry;
  var initial = registry && typeof registry.badgeForName === "function"
    ? registry.badgeForName(title) : null;
  var badgeLabel = opts.badge || (initial && initial.label) || "file";
  var category = opts.category || (initial && initial.category) || "";
  closeDrivePreview();

  var overlay = document.createElement("div");
  overlay.id = "preview-modal";
  overlay.className = "gb-preview-overlay";
  overlay.setAttribute("role", "dialog");
  overlay.setAttribute("aria-modal", "true");
  overlay.setAttribute("aria-label", drivePreviewAriaLabel(title));
  overlay.addEventListener("click", function (event) {
    if (event.target === overlay) closeDrivePreview();
  });

  var shell = document.createElement("div");
  shell.className = "gb-preview-shell gb-pane gb-pane-detail";
  if (opts.path) shell.setAttribute("data-preview-path", opts.path);

  var header = document.createElement("div");
  header.className = "gb-preview-header";
  var heading = document.createElement("div");
  heading.className = "gb-preview-heading";
  heading.appendChild(drivePreviewElement("h3", "gb-preview-title", title));
  var badgeEl = drivePreviewElement("span", "gb-preview-badge", String(badgeLabel || "file").toUpperCase());
  badgeEl.setAttribute("data-format-badge", "1");
  heading.appendChild(badgeEl);
  var categoryEl = drivePreviewElement("span", "gb-preview-category",
    category ? driveFormatCategoryLabel(category) : "");
  categoryEl.setAttribute("data-format-category-label", "1");
  if (category) categoryEl.setAttribute("data-format-category", category);
  heading.appendChild(categoryEl);
  if (opts.size !== undefined && opts.size !== null && opts.size !== "") {
    var size = typeof formatFileSize === "function" ? formatFileSize(opts.size) : opts.size + " B";
    heading.appendChild(drivePreviewElement("span", "gb-preview-size", size));
  }
  header.appendChild(heading);

  var actions = document.createElement("div");
  actions.className = "gb-preview-actions";
  if (opts.blob) {
    actions.appendChild(drivePreviewButton(drivePreviewT("drive-download", "Download"), function () {
      drivePreviewSaveBlob(opts.blob, title);
    }, "is-primary"));
  }
  if (opts.path) {
    if (!opts.readOnly) {
      actions.appendChild(drivePreviewButton(drivePreviewT("drive-format-open", "Open"), function () {
        drivePreviewOpenAction(opts.path, opts.bucket);
      }));
    }
    var pathButton = drivePreviewButton("Copy path", function () {});
    pathButton.addEventListener("click", function () {
      drivePreviewCopy(opts.path, pathButton);
    });
    actions.appendChild(pathButton);
  }
  var closeButton = drivePreviewElement("button", "gb-preview-close", "\u00D7");
  closeButton.type = "button";
  closeButton.setAttribute("aria-label", drivePreviewT("drive-close-preview", "Close preview"));
  closeButton.setAttribute("data-i18n-aria-label", "chat-staged-close");
  closeButton.addEventListener("click", closeDrivePreview);
  actions.appendChild(closeButton);
  header.appendChild(actions);

  var body = document.createElement("div");
  body.className = "gb-preview-body";

  // #3718 — a caller that has a classifier object gets the same banner the
  // server renders. A missing classification is not decorated; the caller's
  // preview request is the authority and fails closed server-side.
  if (opts.classification && window.GBArtifactClassification) {
    var policy = window.GBArtifactClassification;
    var classification = policy.normalize(opts.classification);
    var decision = policy.evaluate({
      artifact: "preview",
      classification: classification,
      grant: { view: true }
    });
    if (decision.outcome === "deny") {
      body.setAttribute("data-classification-blocked", decision.code);
      var unavailable = typeof gbT === "function"
        ? gbT("drive-preview-error", "Preview failed")
        : "Preview failed";
      renderDrivePreviewError(
        body,
        unavailable,
        decision.explanation + (decision.alternative ? " " + decision.alternative : "")
      );
    } else {
      body.insertAdjacentHTML("afterbegin", policy.bannerHtml(decision.metadata));
      body.setAttribute("data-classification", decision.metadata.classification);
    }
  }

  shell.appendChild(header);
  shell.appendChild(body);
  overlay.appendChild(shell);
  var paneRoot = document.querySelector(".drive-container.gb-panes");
  (paneRoot || document.body).appendChild(overlay);
  if (paneRoot && window.GBPanes && typeof window.GBPanes.init === "function") {
    window.GBPanes.init(paneRoot);
  }
  if (paneRoot && window.matchMedia && window.matchMedia("(max-width: 767px)").matches) {
    paneRoot.classList.add("is-detail-open");
  }

  previewShellKeyHandler = function (event) {
    if (event.key === "Escape") closeDrivePreview();
  };
  document.addEventListener("keydown", previewShellKeyHandler);
  closeButton.focus();

  return {
    modal: overlay, shell: shell, header: header, body: body,
    badgeEl: badgeEl, categoryEl: categoryEl,
    classificationBanner: body.querySelector ? body.querySelector(".gb-artifact-classification") : null
  };
}

function drivePreviewClearBody(body, shell) {
  var banner = shell && shell.classificationBanner ? shell.classificationBanner : null;
  while (body.firstChild) {
    var child = body.firstChild;
    if (banner && child === banner) {
      // Detach temporarily via removing everything else; re-append below.
      body.removeChild(child);
      continue;
    }
    body.removeChild(child);
  }
  if (banner) body.appendChild(banner);
}



function drivePreviewMediaUrl(blob) {
  previewShellObjectUrl = URL.createObjectURL(blob);
  return previewShellObjectUrl;
}

function showDrivePdfPreview(body, blob) {
  var url = drivePreviewMediaUrl(blob);
  var frame = drivePreviewElement("iframe", "gb-preview-frame");
  frame.title = drivePreviewT("drive-pdf-preview", "PDF preview");
  frame.src = url;
  body.appendChild(frame);
  var bar = drivePreviewNoticeBar(["Embedded PDF viewing depends on the browser."], [
    drivePreviewButton(drivePreviewT("drive-format-open-new-tab", "Open in new tab"), function () { var w = window.GBOpen.external(url); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "drivePreviewButton") : console.error("drivePreviewButton", e); } } })
  ]);
  body.insertBefore(bar, frame);
}

function drivePreviewRendererFor(metadata) {
  if (!metadata || !metadata.format) return "metadata";
  if (metadata.status === "empty" || metadata.status === "encrypted" || metadata.status === "corrupt") {
    return "metadata";
  }
  var renderer = metadata.format.renderer;
  if (renderer === "image") return "image";
  if (renderer === "pdf") return "pdf";
  if (renderer === "video") return "video";
  if (renderer === "audio") return "audio";
  if (renderer === "text" || renderer === "rich-text") return "text";
  if (renderer === "archive-list") return "archive";
  if (renderer === "office") return "office";
  return "metadata";
}

function drivePreviewUpdateShell(shell, metadata, context) {
  if (!shell || !metadata) return;
  var format = metadata.format;
  var registry = window.DriveFormatRegistry;
  var formatBadge = format
    ? (registry && typeof registry.badgeForName === "function"
      ? registry.badgeForName("file." + (format.primaryExtension || format.id)).label
      : String(format.id || "FILE").toUpperCase())
    : "FILE";
  shell.shell.setAttribute("data-metadata-status", metadata.status_code || "");
  if (format) {
    shell.shell.setAttribute("data-format-id", format.id);
    shell.shell.setAttribute("data-format-category", format.category);
    if (format.mime) shell.shell.setAttribute("data-mime", format.mime);
  } else {
    shell.shell.setAttribute("data-format-id", "unknown");
    shell.shell.setAttribute("data-format-category", "unknown");
  }
  if (metadata.file && metadata.file.sha256) {
    shell.shell.setAttribute("data-sha256", metadata.file.sha256);
    shell.modal.setAttribute("data-sha256", metadata.file.sha256);
  }
  if (format && format.mime) shell.modal.setAttribute("data-mime", format.mime);
  if (shell.badgeEl) {
    shell.badgeEl.textContent = String(formatBadge || "FILE").toUpperCase();
    if (format) shell.badgeEl.setAttribute("data-format-id", format.id);
  }
  if (shell.categoryEl) {
    shell.categoryEl.textContent = format ? driveFormatCategoryLabel(format.category) : "";
    shell.categoryEl.setAttribute("data-format-category", format ? format.category : "unknown");
  }
  if (context && context.path) shell.modal.setAttribute("data-preview-path", context.path);
}

function renderDrivePreviewResolved(shell, metadata, context) {
  // Keep classification denial untouched.
  if (shell.body.getAttribute("data-classification-blocked")) return;
  var body = shell.body;
  drivePreviewClearBody(body, shell);

  var contentHost = drivePreviewElement("div", "gb-preview-content");
  body.appendChild(contentHost);
  var renderer = drivePreviewRendererFor(metadata);
  var noPreview = false;

  if (renderer === "image" && context.blob) {
    showDriveImagePreview(contentHost, context.blob);
  } else if (renderer === "pdf" && context.blob) {
    showDrivePdfPreview(contentHost, context.blob);
  } else if (renderer === "video" && context.blob) {
    showDriveVideoPreview(contentHost, context.blob);
  } else if (renderer === "audio" && context.blob) {
    showDriveAudioPreview(contentHost, context.blob);
  } else if (renderer === "text" && context.blob) {
    var loading = renderDrivePreviewMessage(contentHost, drivePreviewT("drive-preview-reading", "Reading file..."));
    var byteLimited = context.blob.size > PREVIEW_BYTE_LIMIT;
    var source = byteLimited ? context.blob.slice(0, PREVIEW_BYTE_LIMIT) : context.blob;
    context.byteLimited = byteLimited;
    context.ext = metadata.format && metadata.format.primaryExtension
      ? metadata.format.primaryExtension : context.ext;
    readDrivePreviewText(source).then(function (text) {
      loading.remove();
      renderDrivePreviewText(contentHost, text, context);
    }, function (err) {
      loading.remove();
      renderDrivePreviewError(contentHost, "Preview failed",
        err && err.message ? err.message : "The file could not be read.");
    });
  } else if (renderer === "archive" && context.blob) {
    renderDriveArchivePreview(contentHost, metadata, context);
  } else {
    noPreview = true;
    drivePreviewRenderNoPreview(contentHost, metadata, context);
  }

  var metaHost = drivePreviewElement("div", "gb-preview-metadata-host");
  body.appendChild(metaHost);
  drivePreviewMetadataCard(metaHost, metadata, context, {
    open: noPreview || metadata.status !== "ok"
  });
  drivePreviewUpdateShell(shell, metadata, context);
}

function drivePreviewLoadMetadata(shell, context) {
  var registry = window.DriveFormatRegistry;
  var body = shell.body;
  drivePreviewClearBody(body, shell);
  var loading = renderDrivePreviewMessage(body, drivePreviewT("drive-preview-reading-metadata", "Reading file metadata..."));

  if (!context.blob || typeof context.blob.size !== "number") {
    loading.remove();
    var generic = drivePreviewGenericMetadata(context.fileName, 0, "failed");
    renderDrivePreviewResolved(shell, generic, context);
    return Promise.resolve(generic);
  }

  var extraction;
  if (registry && typeof registry.extractMetadataAsync === "function") {
    extraction = registry.extractMetadataAsync(context.blob, context.fileName, {
      modified: context.modified || null,
      etag: context.etag || null
    });
  } else {
    extraction = Promise.resolve(drivePreviewGenericMetadata(context.fileName, context.blob.size, "partial"));
  }
  return extraction.then(function (metadata) {
    var resolved = metadata || drivePreviewGenericMetadata(context.fileName, context.blob.size, "failed");
    var merge = typeof driveArchiveMergeServerSummary === "function"
      ? driveArchiveMergeServerSummary(resolved, context)
      : Promise.resolve(resolved);
    return merge.then(function (finalMeta) {
      loading.remove();
      renderDrivePreviewResolved(shell, finalMeta, context);
      return finalMeta;
    }, function () {
      loading.remove();
      renderDrivePreviewResolved(shell, resolved, context);
      return resolved;
    });
  }, function (error) {
    loading.remove();
    var failed = drivePreviewGenericMetadata(context.fileName, context.blob.size, "failed");
    failed.errors.push(String(error && error.message ? error.message : error));
    renderDrivePreviewResolved(shell, failed, context);
    return failed;
  });
}

function showPreviewModal(fileName, ext, blob, path, classification, bucket, readOnly) {
  var normalizedExt = String(ext || "").toLowerCase();
  var registry = window.DriveFormatRegistry;
  var badge = registry && typeof registry.badgeForName === "function"
    ? registry.badgeForName(fileName || "").label : (normalizedExt || "file");
  var shell = openDrivePreviewShell({
    title: fileName || "Preview",
    readOnly: readOnly,
    badge: badge,
    size: blob && blob.size ? blob.size : 0,
    blob: blob,
    path: path,
    bucket: bucket,
    classification: classification
  });
  var context = {
    fileName: fileName,
    ext: normalizedExt,
    blob: blob,
    path: path,
    bucket: bucket
  };
  context.retryMetadata = function () {
    drivePreviewLoadMetadata(shell, context);
  };
  if (shell.body.getAttribute("data-classification-blocked")) {
    return Promise.resolve(null);
  }
  return drivePreviewLoadMetadata(shell, context);
}

function showOfficePreviewModal(fileName, html, options) {
  var opts = options || {};
  var initial = opts.metadata || drivePreviewGenericMetadata(fileName, 0, "failed");
  var registry = window.DriveFormatRegistry;
  var desc = registry && typeof registry.describeName === "function" ? registry.describeName(fileName) : null;
  var shell = openDrivePreviewShell({
    title: fileName,
    readOnly: opts.readOnly,
    badge: desc && desc.format ? registry.badgeForName(fileName).label : "office",
    category: desc && desc.format ? desc.format.category : "document",
    path: opts.path || "",
    bucket: opts.bucket || ""
  });
  var page = drivePreviewElement("div", "gb-preview-office");
  page.innerHTML = html;
  shell.body.appendChild(page);
  var metaHost = drivePreviewElement("div", "gb-preview-metadata-host");
  shell.body.appendChild(metaHost);
  var context = {
    fileName: fileName,
    path: opts.path || "",
    bucket: opts.bucket || ""
  };
  function paint(metadata) {
    while (metaHost.firstChild) metaHost.removeChild(metaHost.firstChild);
    drivePreviewMetadataCard(metaHost, metadata, context, { open: metadata.status !== "ok" });
    drivePreviewUpdateShell(shell, metadata, { fileName: fileName, path: opts.path || "" });
  }
  context.retryMetadata = function () {
    if (typeof fetchDriveFileMetadata !== "function" || !opts.path) return;
    fetchDriveFileMetadata(opts.path, opts.bucket).then(function (fresh) {
      paint(fresh || drivePreviewGenericMetadata(fileName, 0, "failed"));
    }, function () {
      paint(drivePreviewGenericMetadata(fileName, 0, "failed"));
    });
  };
  paint(initial);
  return shell;
}
