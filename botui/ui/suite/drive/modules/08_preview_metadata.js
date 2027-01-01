"use strict";

/* #4661 — Drive metadata card, status messages and no-preview copy. */

var DRIVE_FORMAT_CATEGORY_FALLBACK = {
  archive: "Archive",
  document: "Document",
  spreadsheet: "Spreadsheet",
  presentation: "Presentation",
  image: "Image",
  audio: "Audio",
  video: "Video",
  code: "Code",
  data: "Data",
  config: "Configuration",
  font: "Font",
  email: "Email",
  calendar: "Calendar",
  contact: "Contact",
  "disk-image": "Disk image",
  installer: "Installer",
  executable: "Executable",
  database: "Database",
  "3d": "3D model",
  cad: "CAD",
  text: "Text",
  unknown: "Unknown"
};

var DRIVE_FORMAT_FACT_LABELS = {
  format: "Format",
  category: "Category",
  mime: "MIME type",
  extension: "Extension",
  size: "Size",
  sha256: "SHA-256",
  detection: "Detection",
  confidence: "Confidence",
  spoofed: "Extension mismatch",
  entryCount: "Entries",
  totalUncompressed: "Uncompressed size",
  totalCompressed: "Compressed size",
  ratio: "Compression ratio",
  encrypted: "Encrypted",
  originalName: "Original name",
  topLevelNames: "Top level entries",
  dimensions: "Dimensions",
  colorSpace: "Color space",
  depth: "Bit depth",
  animated: "Animated",
  pages: "Pages",
  sheets: "Sheets",
  slides: "Slides",
  title: "Title",
  author: "Author",
  duration: "Duration",
  codec: "Codec",
  sampleRate: "Sample rate",
  channels: "Channels",
  encoding: "Encoding",
  lineCount: "Lines",
  valid: "Valid",
  formatVersion: "Format version",
  tables: "Tables",
  family: "Family",
  style: "Style",
  architecture: "Architecture",
  bits: "Bits",
  pageSize: "Page size",
  triangles: "Triangles",
  vertices: "Vertices",
  subject: "Subject",
  from: "From",
  date: "Date",
  modified: "Modified",
  blocks: "Blocks",
  streamCheck: "Integrity check",
  compressionLevel: "Compression level",
  container: "Container",
  volumeId: "Volume ID",
  systemId: "System ID",
  volumeSetId: "Volume set ID",
  publisher: "Publisher",
  preparer: "Data preparer",
  application: "Application",
  blockCount: "Block count",
  blockSize: "Block size",
  volumeSetSize: "Volume set size",
  volumeSequence: "Volume sequence"
};

function drivePreviewT(key, fallback, params) {
  var text = fallback;
  try {
    if (typeof gbT === "function") {
      var value = params ? gbT(key, fallback, params) : gbT(key, fallback);
      if (value) text = value;
    }
  } catch (error) { /* fall back */ }
  if (params && typeof text === "string") {
    return text.replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }
  return text;
}

function driveFormatCategoryLabel(category) {
  var key = "drive-format-category-" + String(category || "unknown").replace(/[^a-z0-9]+/gi, "-").toLowerCase();
  return drivePreviewT(key, DRIVE_FORMAT_CATEGORY_FALLBACK[category] || "Unknown");
}

function driveFormatFactLabel(key) {
  var kebab = String(key).replace(/([a-z0-9])([A-Z])/g, "$1-$2").toLowerCase();
  return drivePreviewT("drive-format-fact-" + kebab, DRIVE_FORMAT_FACT_LABELS[key] || key);
}

function driveFormatMethodLabel(method) {
  var kebab = String(method || "none").replace(/[^a-z0-9+]+/gi, "-").toLowerCase();
  var fallbacks = {
    "magic": "Magic bytes", "text-extension": "Text + extension", "sniff": "Content sniffing",
    "text": "Text content", "extension": "Extension only", "none": "None"
  };
  return drivePreviewT("drive-format-method-" + kebab, fallbacks[kebab] || method);
}

function driveFormatConfidenceLabel(level) {
  var kebab = String(level || "low").toLowerCase();
  var fallbacks = { high: "High", medium: "Medium", low: "Low" };
  return drivePreviewT("drive-format-confidence-" + kebab, fallbacks[kebab] || level);
}

function driveFormatFactValue(key, value) {
  if (key === "category") return driveFormatCategoryLabel(value);
  if (key === "confidence") return driveFormatConfidenceLabel(value);
  if (key === "detection") {
    var parts = String(value || "").split(" / ");
    if (parts.length === 2) {
      return driveFormatMethodLabel(parts[0]) + " / " + driveFormatConfidenceLabel(parts[1]);
    }
  }
  if ((key === "encrypted" || key === "valid" || key === "animated" ||
       key === "signed" || key === "spoofed") && (value === "true" || value === "false")) {
    var yes = value === "true";
    return drivePreviewT(yes ? "drive-format-value-yes" : "drive-format-value-no", yes ? "Yes" : "No");
  }
  return value;
}

function driveFormatStatusLabel(status) {
  var fallbacks = {
    ok: "OK", partial: "Partial", encrypted: "Encrypted", truncated: "Truncated",
    corrupt: "Corrupt", empty: "Empty", not_catalogued: "Not catalogued", failed: "Metadata error"
  };
  return drivePreviewT("drive-format-status-" + String(status || "ok").replace(/_/g, "-"),
    fallbacks[status] || String(status || "ok"));
}

function driveFormatStatusDetail(status) {
  if (status === "encrypted") {
    return drivePreviewT("drive-format-encrypted-detail",
      "This file is encrypted or password-protected. Content preview is not available.");
  }
  if (status === "truncated") {
    return drivePreviewT("drive-format-truncated",
      "The file is truncated or damaged; metadata is partial.");
  }
  if (status === "corrupt") {
    return drivePreviewT("drive-format-corrupt",
      "The file appears corrupt; metadata may be incomplete.");
  }
  if (status === "empty") {
    return drivePreviewT("drive-format-empty-detail", "This file has no content to preview.");
  }
  if (status === "not_catalogued") {
    return drivePreviewT("drive-format-uncatalogued-detail",
      "This format is not in the Drive format registry. Generic file facts are shown.");
  }
  if (status === "partial") {
    return drivePreviewT("drive-format-partial-detail",
      "Some metadata could not be read within the bounded metadata limits.");
  }
  if (status === "failed") {
    return drivePreviewT("drive-format-metadata-failed",
      "Metadata could not be read. Generic facts are shown; retry or download the file.");
  }
  return "";
}

function driveFormatNoPreviewInfo(metadata) {
  var status = metadata && metadata.status;
  if (status === "empty") {
    return {
      title: drivePreviewT("drive-format-no-preview-title", "Preview not available for this format"),
      detail: drivePreviewT("drive-format-empty-detail", "This file has no content to preview.")
    };
  }
  if (status === "encrypted") {
    return {
      title: drivePreviewT("drive-format-encrypted-title", "Encrypted file"),
      detail: drivePreviewT("drive-format-encrypted-detail",
        "This file is encrypted or password-protected. Content preview is not available.")
    };
  }
  if (status === "corrupt") {
    return {
      title: drivePreviewT("drive-format-corrupt-title", "File may be corrupt"),
      detail: drivePreviewT("drive-format-corrupt",
        "The file appears corrupt; metadata may be incomplete.")
    };
  }
  if (status === "truncated") {
    return {
      title: drivePreviewT("drive-format-truncated-title", "File is truncated"),
      detail: drivePreviewT("drive-format-truncated",
        "The file is truncated or damaged; metadata is partial.")
    };
  }
  if (status === "not_catalogued" || !metadata || !metadata.format) {
    return {
      title: drivePreviewT("drive-format-uncatalogued-title", "Format not catalogued"),
      detail: drivePreviewT("drive-format-uncatalogued-detail",
        "This format is not in the Drive format registry. Generic file facts are shown.")
    };
  }
  if (metadata.format.renderer === "archive-metadata") {
    return {
      title: drivePreviewT("drive-format-archive-title", "Archive metadata"),
      detail: drivePreviewT("drive-format-archive-no-listing",
        "Listing is unavailable for this archive format; metadata is shown instead.")
    };
  }
  return {
    title: drivePreviewT("drive-format-no-preview-title", "Preview not available for this format"),
    detail: drivePreviewT("drive-format-no-preview-detail",
      "This file type is catalogued, but the browser cannot render its content. Download or open it with its own application.")
  };
}

function drivePreviewGenericMetadata(fileName, size, status) {
  var registry = window.DriveFormatRegistry;
  var desc = registry && typeof registry.describeName === "function" ? registry.describeName(fileName) : null;
  var format = desc && desc.format ? {
    id: desc.format.id,
    name: desc.format.name,
    category: desc.format.category,
    mime: (desc.format.mime && desc.format.mime[0]) || null,
    extensions: desc.format.extensions || [],
    primaryExtension: (desc.format.extensions && desc.format.extensions[0]) || desc.extension,
    renderer: desc.format.renderer,
    previewable: !!desc.format.previewable,
    icon: desc.format.icon,
    tone: desc.format.tone,
    fields: desc.format.fields || []
  } : null;
  return {
    registry_version: registry ? registry.version : "unavailable",
    status: status || "failed",
    status_code: registry && registry.statusCodeFor ? registry.statusCodeFor(status || "failed") : "metadata-failed",
    format: format,
    detection: {
      method: "none",
      confidence: "low",
      formatId: format ? format.id : null,
      mime: format ? format.mime : null,
      category: format ? format.category : "unknown",
      warnings: ["metadata-failed"],
      mismatch: false,
      spoofed: false,
      expectedExtension: desc ? desc.extension : null,
      extension: desc ? desc.extension : null,
      extensionCatalogued: !!(desc && desc.format),
      catalogued: !!(desc && desc.format)
    },
    file: { name: fileName || "file", size: size || 0, sha256: null, modified: null },
    facts: {},
    warnings: ["metadata-failed"],
    errors: [],
    limits: {}
  };
}


function drivePreviewMetadataFacts(metadata) {
  var registry = window.DriveFormatRegistry;
  if (registry && typeof registry.keyFacts === "function") return registry.keyFacts(metadata);
  return [];
}

function drivePreviewMetadataCard(container, metadata, context, options) {
  var opts = options || {};
  var meta = metadata || drivePreviewGenericMetadata(context && context.fileName, context && context.blob ? context.blob.size : 0, "failed");
  var status = meta.status || "failed";
  var registry = window.DriveFormatRegistry;
  var format = meta.format;
  var details = drivePreviewElement("details", "gb-preview-metadata");
  details.setAttribute("data-format-metadata", "1");
  details.setAttribute("data-metadata", "1");
  details.setAttribute("data-metadata-status", meta.status_code || (registry && registry.statusCodeFor ? registry.statusCodeFor(status) : "metadata-" + status));
  if (format) {
    details.setAttribute("data-format-id", format.id);
    details.setAttribute("data-format-category", format.category);
    details.setAttribute("data-format-name", format.name);
    if (format.mime) details.setAttribute("data-mime", format.mime);
  } else {
    details.setAttribute("data-format-id", "unknown");
    details.setAttribute("data-format-category", "unknown");
  }
  if (meta.file && meta.file.sha256) details.setAttribute("data-sha256", meta.file.sha256);
  if (opts.open || status !== "ok") details.open = true;

  var summary = drivePreviewElement("summary", "gb-preview-metadata-summary");
  summary.appendChild(drivePreviewElement("span", "gb-preview-metadata-title",
    drivePreviewT("drive-format-metadata", "Metadata")));
  summary.appendChild(drivePreviewElement("span", "gb-preview-metadata-format",
    format ? format.name : drivePreviewT("drive-format-unknown-format", "Format not catalogued")));
  if (format) {
    summary.appendChild(drivePreviewElement("span", "gb-preview-metadata-category",
      driveFormatCategoryLabel(format.category)));
  }
  var statusEl = drivePreviewElement("span", "gb-preview-metadata-status status-" + status,
    driveFormatStatusLabel(status));
  statusEl.setAttribute("data-status-code", meta.status_code || ("metadata-" + status));
  summary.appendChild(statusEl);
  details.appendChild(summary);

  var content = drivePreviewElement("div", "gb-preview-metadata-body");

  var detailText = driveFormatStatusDetail(status);
  if (detailText) {
    var statusBox = drivePreviewElement("div", "gb-preview-metadata-callout status-" + status, detailText);
    statusBox.setAttribute("role", status === "ok" || status === "partial" ? "status" : "alert");
    statusBox.setAttribute("data-metadata-status-callout", meta.status_code || ("metadata-" + status));
    content.appendChild(statusBox);
  }

  var detection = meta.detection || {};
  if (detection.spoofed) {
    var spoofBox = drivePreviewElement("div", "gb-preview-metadata-warning", "");
    spoofBox.setAttribute("role", "alert");
    spoofBox.setAttribute("data-detection-mismatch", "1");
    var expected = detection.expectedExtension ? "." + detection.expectedExtension : "";
    var detected = format && format.primaryExtension ? "." + format.primaryExtension : "";
    spoofBox.textContent = drivePreviewT("drive-format-spoofed",
      "Extension does not match the file content.") +
      (expected || detected ? " (" + expected + " → " + detected + ")" : "");
    content.appendChild(spoofBox);
  }

  var facts = drivePreviewMetadataFacts(meta);
  if (facts.length) {
    var dl = drivePreviewElement("dl", "gb-preview-metadata-facts");
    facts.forEach(function (fact) {
      var row = drivePreviewElement("div", "gb-preview-metadata-fact");
      row.setAttribute("data-fact-key", fact.key);
      row.appendChild(drivePreviewElement("dt", "gb-preview-fact-label", driveFormatFactLabel(fact.key)));
      var dd = drivePreviewElement("dd", "gb-preview-fact-value", driveFormatFactValue(fact.key, fact.value));
      if (fact.key === "sha256") {
        dd.className += " gb-preview-fact-sha";
        dd.setAttribute("data-sha256", fact.value);
      }
      row.appendChild(dd);
      dl.appendChild(row);
    });
    content.appendChild(dl);
  }

  if (status !== "ok" || opts.retry) {
    var retryRow = drivePreviewElement("div", "gb-preview-metadata-actions");
    if (context && typeof context.retryMetadata === "function") {
      var retryButton = drivePreviewButton(drivePreviewT("drive-format-retry", "Retry metadata"), function () {
        context.retryMetadata();
      });
      retryButton.setAttribute("data-metadata-retry", "1");
      retryRow.appendChild(retryButton);
    }
    if (context && context.blob) {
      retryRow.appendChild(drivePreviewButton(drivePreviewT("drive-download", "Download"), function () {
        drivePreviewSaveBlob(context.blob, context.fileName);
      }));
    }
    if (context && context.path && typeof openFile === "function") {
      retryRow.appendChild(drivePreviewButton(drivePreviewT("drive-format-open", "Open"), function () {
        drivePreviewOpenAction(context.path, context.bucket);
      }));
    }
    if (retryRow.children.length) content.appendChild(retryRow);
  }

  details.appendChild(content);
  container.appendChild(details);
  return details;
}

function drivePreviewRenderNoPreview(container, metadata, context) {
  var info = driveFormatNoPreviewInfo(metadata);
  var box = drivePreviewElement("div", "gb-preview-no-preview");
  box.setAttribute("data-no-preview-reason", (metadata && metadata.status_code) || "metadata-unavailable");
  box.appendChild(drivePreviewElement("h4", "gb-preview-no-preview-title", info.title));
  if (info.detail) box.appendChild(drivePreviewElement("p", "gb-preview-no-preview-detail", info.detail));
  var actions = drivePreviewElement("div", "gb-preview-no-preview-actions");
  if (context && context.blob) {
    actions.appendChild(drivePreviewButton(drivePreviewT("drive-download", "Download"), function () {
      drivePreviewSaveBlob(context.blob, context.fileName);
    }, "is-primary"));
  }
  if (context && context.path && typeof openFile === "function") {
    actions.appendChild(drivePreviewButton(drivePreviewT("drive-format-open", "Open"), function () {
      drivePreviewOpenAction(context.path, context.bucket);
    }));
  }
  if (context && typeof context.retryMetadata === "function" && metadata && metadata.status !== "ok") {
    actions.appendChild(drivePreviewButton(drivePreviewT("drive-format-retry", "Retry metadata"), function () {
      context.retryMetadata();
    }));
  }
  if (actions.children.length) box.appendChild(actions);
  container.appendChild(box);
}


function renderDrivePreviewRenderMessage(container, message, context) {
  var box = drivePreviewElement("div", "gb-preview-no-preview");
  box.appendChild(drivePreviewElement("p", "gb-preview-no-preview-detail", message));
  var actions = drivePreviewElement("div", "gb-preview-no-preview-actions");
  if (context && context.blob) {
    actions.appendChild(drivePreviewButton(drivePreviewT("drive-download", "Download"), function () {
      drivePreviewSaveBlob(context.blob, context.fileName);
    }, "is-primary"));
  }
  if (context && context.path && typeof openFile === "function") {
    actions.appendChild(drivePreviewButton(drivePreviewT("drive-format-open", "Open"), function () {
      drivePreviewOpenAction(context.path, context.bucket);
    }));
  }
  if (actions.children.length) box.appendChild(actions);
  container.appendChild(box);
}
