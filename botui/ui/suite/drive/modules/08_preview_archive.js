"use strict";

/* #4661 — Drive archive listing preview (no extraction). */

function drivePreviewFormatBytes(value) {
  var registry = window.DriveFormatRegistry;
  if (registry && typeof registry.formatBytes === "function") return registry.formatBytes(value);
  return typeof formatFileSize === "function" ? formatFileSize(value) : String(value);
}

function renderDriveArchivePreview(container, metadata, context) {
  var archive = metadata && metadata.facts ? metadata.facts.archive : null;
  var status = metadata ? metadata.status : "ok";
  var notes = [];
  if (status === "encrypted") {
    notes.push(drivePreviewT("drive-format-encrypted-detail",
      "This file is encrypted or password-protected. Content preview is not available."));
  } else if (status === "truncated") {
    notes.push(drivePreviewT("drive-format-truncated",
      "The file is truncated or damaged; metadata is partial."));
  } else if (status === "corrupt") {
    notes.push(drivePreviewT("drive-format-corrupt",
      "The file appears corrupt; metadata may be incomplete."));
  }
  if (!archive) {
    renderDrivePreviewRenderMessage(container,
      drivePreviewT("drive-format-archive-no-listing",
        "Listing is unavailable for this archive format; metadata is shown instead."), context);
    return;
  }
  var entries = archive.entries || [];
  if (!entries.length) {
    var message = drivePreviewT("drive-format-archive-no-listing",
      "Listing is unavailable for this archive format; metadata is shown instead.");
    var bar = drivePreviewNoticeBar(notes.concat([message]), [
      drivePreviewDownloadButton(context, drivePreviewT("drive-download", "Download"))
    ]);
    container.appendChild(bar);
    return;
  }

  var summary = drivePreviewT("drive-format-archive-contents", "Archive contents") + " · " +
    entries.length + " " + drivePreviewT("drive-format-entries-label", "entries");
  if (archive.totalUncompressed !== null && archive.totalUncompressed !== undefined) {
    summary += " · " + drivePreviewFormatBytes(archive.totalUncompressed);
  }
  if (archive.ratio !== null && archive.ratio !== undefined) {
    summary += " · " + archive.ratio + ":1";
  }
  var topBar = drivePreviewNoticeBar(notes.concat([summary]), [
    drivePreviewDownloadButton(context, drivePreviewT("drive-download", "Download"))
  ]);
  container.appendChild(topBar);

  var wrap = drivePreviewElement("div", "gb-preview-table-wrap gb-preview-archive-table");
  var table = drivePreviewElement("table", "gb-preview-table");
  var caption = drivePreviewElement("caption", "gb-preview-caption",
    drivePreviewT("drive-format-archive-contents", "Archive contents") + " (" + entries.length + ")");
  table.appendChild(caption);
  var thead = document.createElement("thead");
  var headRow = document.createElement("tr");
  [
    ["drive-format-archive-name", "Name"],
    ["drive-format-archive-size", "Size"],
    ["drive-format-archive-compressed", "Compressed"],
    ["drive-format-archive-modified", "Modified"]
  ].forEach(function (pair) {
    var th = drivePreviewElement("th", "gb-preview-th", drivePreviewT(pair[0], pair[1]));
    th.scope = "col";
    headRow.appendChild(th);
  });
  thead.appendChild(headRow);
  table.appendChild(thead);
  var tbody = document.createElement("tbody");
  entries.slice(0, 500).forEach(function (entry, index) {
    var tr = drivePreviewElement("tr", index % 2 === 1 ? "gb-preview-row is-odd" : "gb-preview-row");
    var nameCell = drivePreviewElement("td", "gb-preview-td gb-archive-name", entry.name);
    if (entry.directory) nameCell.setAttribute("data-archive-directory", "1");
    if (entry.encrypted) nameCell.setAttribute("data-archive-encrypted", "1");
    tr.appendChild(nameCell);
    tr.appendChild(drivePreviewElement("td", "gb-preview-td gb-cell-number",
      drivePreviewFormatBytes(entry.size)));
    tr.appendChild(drivePreviewElement("td", "gb-preview-td gb-cell-number",
      entry.compressedSize !== undefined && entry.compressedSize !== null
        ? drivePreviewFormatBytes(entry.compressedSize) : "—"));
    tr.appendChild(drivePreviewElement("td", "gb-preview-td gb-cell-date",
      entry.modified || "—"));
    tbody.appendChild(tr);
  });
  table.appendChild(tbody);
  wrap.appendChild(table);
  container.appendChild(wrap);
}
