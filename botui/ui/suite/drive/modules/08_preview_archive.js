"use strict";

/* #4663 — Drive archive preview: listing, folder navigation, extraction and
   per-entry preview/download. Built on the #4661 metadata facts contract. */

function drivePreviewFormatBytes(value) {
  var registry = window.DriveFormatRegistry;
  if (registry && typeof registry.formatBytes === "function") return registry.formatBytes(value);
  return typeof formatFileSize === "function" ? formatFileSize(value) : String(value);
}

function driveArchivePreviewT(key, fallback) {
  try {
    if (typeof gbT === "function") {
      var value = gbT(key, fallback);
      if (value) return value;
    }
  } catch (error) { /* fall back */ }
  return fallback;
}

var DRIVE_ARCHIVE_REASON_FALLBACK = {
  "unsupported-format": "This archive format is not supported for listing or extraction yet. Download the file to inspect it locally.",
  "codec-unavailable": "This compression codec is not available on the server. Download the file to inspect it locally.",
  "multi-volume-archive": "Multi-volume archives are not supported. Combine all volumes locally first.",
  "document-container-not-archive": "This is an Office document package, not a file archive. Open it in its app instead.",
  "encrypted-archive": "This archive or entry is password-protected. Content cannot be read without the password.",
  "password-required": "A password is required to read this archive.",
  "corrupt-archive": "The archive is corrupt and cannot be extracted safely.",
  "truncated-archive": "The archive is truncated or incomplete.",
  "traversal-blocked": "An entry tries to escape the destination folder (path traversal) and was refused.",
  "symlink-blocked": "The archive contains links; links are never extracted as active files.",
  "special-file-blocked": "The archive contains a special file or setuid entry and was refused.",
  "duplicate-entry": "The archive contains duplicate or case-colliding entry names.",
  "budget-exceeded": "The archive exceeds the entry or size budget.",
  "archive-bomb": "The archive compression ratio is unsafe (possible archive bomb).",
  "invalid-name": "The archive name or entry path is invalid.",
  "no-entries": "No extractable entries were selected.",
  "conflict": "A file with this name already exists in the destination.",
  "not-found": "The archive or entry could not be found."
};

function driveArchiveReasonLabel(code) {
  var kebab = String(code || "unsupported-format").replace(/_/g, "-");
  return driveArchivePreviewT("drive-archive-reason-" + kebab,
    DRIVE_ARCHIVE_REASON_FALLBACK[kebab] || DRIVE_ARCHIVE_REASON_FALLBACK["unsupported-format"]);
}

function driveArchiveReasonFor(metadata, archive) {
  if (archive && archive.reason) return String(archive.reason);
  var status = metadata ? metadata.status : "ok";
  if (status === "encrypted") return "encrypted_archive";
  if (status === "corrupt") return "corrupt_archive";
  if (status === "truncated") return "truncated_archive";
  var id = metadata && metadata.format ? String(metadata.format.id || "") : "";
  if (id === "7z" || id === "rar" || id === "cab" || id === "iso" || id === "rpm") {
    return "unsupported_format";
  }
  return "";
}

var DRIVE_ARCHIVE_SERVER_FORMATS = ["gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz4", "tlz4"];

function driveArchiveMergeServerSummary(metadata, context) {
  if (!metadata || !metadata.format || !context || !context.path) return Promise.resolve(metadata);
  var id = String(metadata.format.id || "");
  if (DRIVE_ARCHIVE_SERVER_FORMATS.indexOf(id) === -1) return Promise.resolve(metadata);
  var api = window.DriveArchiveApi;
  var ui = window.DriveArchiveUi;
  if (!api || !ui || typeof ui.serverArchiveSummary !== "function") return Promise.resolve(metadata);
  return api.list(context.path, { bucket: context.bucket }).then(function (summary) {
    return ui.serverArchiveSummary(metadata, summary) || metadata;
  }, function () {
    return metadata;
  });
}

var __driveArchiveBaseNoPreviewInfo = typeof driveFormatNoPreviewInfo === "function"
  ? driveFormatNoPreviewInfo : null;

function __driveArchiveNoPreviewInfo(metadata) {
  var info = __driveArchiveBaseNoPreviewInfo
    ? __driveArchiveBaseNoPreviewInfo(metadata)
    : {
      title: driveArchivePreviewT("drive-format-no-preview-title", "Preview not available for this format"),
      detail: driveArchivePreviewT("drive-format-no-preview-detail",
        "This file type is catalogued, but the browser cannot render its content.")
    };
  if (metadata && metadata.format && metadata.format.category === "archive") {
    var archive = metadata.facts && metadata.facts.archive ? metadata.facts.archive : null;
    var code = driveArchiveReasonFor(metadata, archive);
    if (code) info.detail = driveArchiveReasonLabel(code);
  }
  return info;
}

if (__driveArchiveBaseNoPreviewInfo) {
  driveFormatNoPreviewInfo = __driveArchiveNoPreviewInfo;
}

function driveArchiveButton(label, extraClass, onClick) {
  var button = drivePreviewElement("button",
    "gb-preview-btn" + (extraClass ? " " + extraClass : ""), label);
  button.type = "button";
  button.addEventListener("click", onClick);
  return button;
}

function driveArchiveEntryActions(context, entry) {
  var actions = window.DriveArchiveActions;
  if (!actions || !context || !context.path) return null;
  var wrap = drivePreviewElement("span", "gb-archive-row-actions");
  wrap.appendChild(driveArchiveButton(
    driveArchivePreviewT("drive-archive-entry-preview", "Preview"), "is-small",
    function () { actions.previewEntry(context, entry.name); }));
  wrap.appendChild(driveArchiveButton(
    driveArchivePreviewT("drive-archive-entry-download", "Download"), "is-small",
    function () { actions.downloadEntry(context, entry.name); }));
  wrap.appendChild(driveArchiveButton(
    driveArchivePreviewT("drive-archive-extract-entry", "Extract"), "is-small",
    function () { actions.extractEntry(context, entry.name); }));
  return wrap;
}

function renderDriveArchivePreview(container, metadata, context) {
  var archive = metadata && metadata.facts ? metadata.facts.archive : null;
  var status = metadata ? metadata.status : "ok";
  var notes = [];
  if (status === "encrypted") {
    notes.push(driveArchiveReasonLabel("encrypted_archive"));
  } else if (status === "truncated") {
    notes.push(driveArchivePreviewT("drive-format-truncated",
      "The file is truncated or damaged; metadata is partial."));
  } else if (status === "corrupt") {
    notes.push(driveArchivePreviewT("drive-format-corrupt",
      "The file appears corrupt; metadata may be incomplete."));
  }
  if (!archive) {
    renderDrivePreviewRenderMessage(container,
      driveArchivePreviewT("drive-format-archive-no-listing",
        "Listing is unavailable for this archive format; metadata is shown instead."), context);
    return;
  }
  var entries = archive.entries || [];
  if (!entries.length) {
    var reasonCode = driveArchiveReasonFor(metadata, archive);
    var reasonMessage = reasonCode
      ? driveArchiveReasonLabel(reasonCode)
      : driveArchivePreviewT("drive-format-archive-no-listing",
        "Listing is unavailable for this archive format; metadata is shown instead.");
    var reasonBar = drivePreviewNoticeBar(notes.concat([reasonMessage]), [
      drivePreviewDownloadButton(context, drivePreviewT("drive-download", "Download")),
      driveArchiveButton(driveArchivePreviewT("drive-archive-close", "Close"), null, function () {
        if (typeof closeDrivePreview === "function") closeDrivePreview();
      })
    ]);
    reasonBar.setAttribute("data-archive-reason", reasonCode || "no-listing");
    container.appendChild(reasonBar);
    return;
  }

  var actionsApi = window.DriveArchiveActions;
  var canAct = !!(actionsApi && context && context.path);
  var selectedEntries = {};
  var currentFolder = "";
  var entriesByName = {};
  entries.forEach(function (entry) { entriesByName[entry.name] = entry; });

  var summary = driveArchivePreviewT("drive-format-archive-contents", "Archive contents") + " · " +
    entries.length + " " + driveArchivePreviewT("drive-format-entries-label", "entries");
  if (archive.totalUncompressed !== null && archive.totalUncompressed !== undefined) {
    summary += " · " + drivePreviewFormatBytes(archive.totalUncompressed);
  }
  if (archive.ratio !== null && archive.ratio !== undefined) {
    summary += " · " + archive.ratio + ":1";
  }
  var topButtons = [drivePreviewDownloadButton(context, drivePreviewT("drive-download", "Download"))];
  var selectedButton = null;
  if (canAct) {
    topButtons.push(driveArchiveButton(
      driveArchivePreviewT("drive-archive-extract-all", "Extract all"), "is-primary",
      function () { actionsApi.extractAll(context); }));
    topButtons.push(driveArchiveButton(
      driveArchivePreviewT("drive-archive-extract-here", "Extract here"), null,
      function () { actionsApi.extractHere(context); }));
    topButtons.push(driveArchiveButton(
      driveArchivePreviewT("drive-archive-extract-to", "Extract to…"), null,
      function () { actionsApi.extractTo(context); }));
    selectedButton = driveArchiveButton(
      driveArchivePreviewT("drive-archive-extract-selected", "Extract selected"), null,
      function () {
        var chosen = Object.keys(selectedEntries);
        if (chosen.length) actionsApi.extractSelected(context, chosen);
      });
    selectedButton.disabled = true;
    topButtons.push(selectedButton);
  }
  container.appendChild(drivePreviewNoticeBar(notes.concat([summary]), topButtons));

  var navHost = drivePreviewElement("div", "gb-archive-breadcrumb");
  var tableHost = drivePreviewElement("div", "gb-archive-table-host");
  container.appendChild(navHost);
  container.appendChild(tableHost);

  function clearElement(node) {
    while (node.firstChild) node.removeChild(node.firstChild);
  }

  function prefixForFolder(folder) {
    return folder ? folder + "/" : "";
  }

  function childFolders(folder) {
    var prefix = prefixForFolder(folder);
    var seen = {};
    var out = [];
    entries.forEach(function (entry) {
      var name = String(entry.name || "");
      if (prefix && name.indexOf(prefix) !== 0) return;
      var rest = prefix ? name.slice(prefix.length) : name;
      if (!rest) return;
      var slash = rest.indexOf("/");
      if (slash === -1) return;
      var child = rest.slice(0, slash);
      if (child && !seen[child]) {
        seen[child] = true;
        out.push(folder ? folder + "/" + child : child);
      }
    });
    out.sort();
    return out;
  }

  function filteredEntries(folder) {
    if (!folder) return entries;
    var prefix = prefixForFolder(folder);
    return entries.filter(function (entry) {
      return String(entry.name || "").indexOf(prefix) === 0;
    });
  }

  function navigateTo(folder) {
    currentFolder = folder || "";
    renderTable();
  }

  function renderBreadcrumb() {
    clearElement(navHost);
    var all = driveArchiveButton(
      driveArchivePreviewT("drive-archive-folder-all", "All files"),
      "is-small" + (currentFolder ? "" : " is-active"), function () { navigateTo(""); });
    all.setAttribute("data-archive-folder", "");
    navHost.appendChild(all);
    if (currentFolder) {
      var parts = currentFolder.split("/").filter(Boolean);
      var built = "";
      parts.forEach(function (part) {
        built = built ? built + "/" + part : part;
        var segment = driveArchiveButton(part, "is-small is-active",
          function () { navigateTo(built); });
        segment.setAttribute("data-archive-folder", built);
        navHost.appendChild(segment);
      });
    } else {
      childFolders("").slice(0, 20).forEach(function (folder) {
        var chip = driveArchiveButton(folder, "is-small", function () { navigateTo(folder); });
        chip.setAttribute("data-archive-folder", folder);
        navHost.appendChild(chip);
      });
    }
  }

  function updateSelectedButton() {
    if (selectedButton) {
      selectedButton.disabled = Object.keys(selectedEntries).length === 0;
    }
  }

  function renderTable() {
    renderBreadcrumb();
    clearElement(tableHost);
    var visible = filteredEntries(currentFolder);
    var wrap = drivePreviewElement("div", "gb-preview-table-wrap gb-preview-archive-table");
    var table = drivePreviewElement("table", "gb-preview-table");
    var caption = drivePreviewElement("caption", "gb-preview-caption",
      driveArchivePreviewT("drive-format-archive-contents", "Archive contents") + " (" + visible.length + ")");
    table.appendChild(caption);
    var thead = document.createElement("thead");
    var headRow = document.createElement("tr");
    var headers = [
      ["drive-format-archive-name", "Name"],
      ["drive-format-archive-size", "Size"],
      ["drive-format-archive-compressed", "Compressed"],
      ["drive-format-archive-modified", "Modified"]
    ];
    if (canAct) headers.push(["", ""]);
    headers.forEach(function (pair) {
      var th = drivePreviewElement("th", "gb-preview-th",
        pair[0] ? drivePreviewT(pair[0], pair[1]) : "");
      th.scope = "col";
      headRow.appendChild(th);
    });
    thead.appendChild(headRow);
    table.appendChild(thead);
    var tbody = document.createElement("tbody");
    visible.slice(0, 500).forEach(function (entry, index) {
      var tr = drivePreviewElement("tr", index % 2 === 1 ? "gb-preview-row is-odd" : "gb-preview-row");
      var nameCell = drivePreviewElement("td", "gb-preview-td gb-archive-name");
      var nameText = String(entry.name || "");
      var isFolder = !!entry.directory || /\/$/.test(nameText);
      if (isFolder) {
        var folderButton = driveArchiveButton(nameText,
          "is-linkish", function () { navigateTo(nameText.replace(/\/$/, "")); });
        folderButton.setAttribute("data-archive-open-folder", nameText.replace(/\/$/, ""));
        nameCell.appendChild(folderButton);
        nameCell.setAttribute("data-archive-directory", "1");
      } else {
        if (canAct) {
          var checkbox = document.createElement("input");
          checkbox.type = "checkbox";
          checkbox.className = "gb-archive-select";
          checkbox.setAttribute("aria-label",
            driveArchivePreviewT("drive-archive-select-entry", "Select entry") + " " + nameText);
          checkbox.addEventListener("change", function () {
            if (checkbox.checked) selectedEntries[nameText] = true;
            else delete selectedEntries[nameText];
            updateSelectedButton();
          });
          nameCell.appendChild(checkbox);
        }
        nameCell.appendChild(document.createTextNode
          ? document.createTextNode(nameText)
          : drivePreviewElement("span", "gb-archive-entry-name", nameText));
      }
      if (entry.encrypted) nameCell.setAttribute("data-archive-encrypted", "1");
      if (entry.entryType && entry.entryType !== "file" && entry.entryType !== "directory") {
        nameCell.setAttribute("data-archive-entry-type", entry.entryType);
      }
      tr.appendChild(nameCell);
      tr.appendChild(drivePreviewElement("td", "gb-preview-td gb-cell-number",
        drivePreviewFormatBytes(entry.size)));
      tr.appendChild(drivePreviewElement("td", "gb-preview-td gb-cell-number",
        entry.compressedSize !== undefined && entry.compressedSize !== null
          ? drivePreviewFormatBytes(entry.compressedSize) : "—"));
      tr.appendChild(drivePreviewElement("td", "gb-preview-td gb-cell-date",
        entry.modified || "—"));
      if (canAct) {
        var actionCell = drivePreviewElement("td", "gb-preview-td gb-archive-actions-cell");
        if (!isFolder) {
          var rowActions = driveArchiveEntryActions(context, entry);
          if (rowActions) actionCell.appendChild(rowActions);
        }
        tr.appendChild(actionCell);
      }
      tbody.appendChild(tr);
    });
    table.appendChild(tbody);
    wrap.appendChild(table);
    tableHost.appendChild(wrap);
  }

  renderTable();
}
