"use strict";

function renderFiles(files, options) {
    if (typeof cacheRecentFiles === "function") cacheRecentFiles(files || []);
    const content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    const pageOptions = options || {};
    if (!files || files.length === 0) {
        content.innerHTML = '<div class="empty-state drive-empty-folder" role="status" aria-live="polite">'
            + '<svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"></path></svg>'
            + '<h3>' + escapeHtml(driveT("drive-empty-folder", "This folder is empty")) + '</h3>'
            + '<p>' + escapeHtml(driveT("drive-empty-folder-desc", "Upload files or create a new folder to get started.")) + '</p>'
            + '<div class="empty-state-actions">'
            + '<button type="button" class="btn-primary" aria-label="' + escapeHtml(driveT("action-upload", "Upload")) + '" onclick="(window.uploadFile || function(){ var b=document.getElementById(\'upload-btn\'); if(b) b.click(); })()">' + escapeHtml(driveT("action-upload", "Upload")) + '</button>'
            + '<button type="button" class="btn-secondary-empty" aria-label="' + escapeHtml(driveT("drive-new-folder", "New Folder")) + '" onclick="(window.createFolder || (window.DriveModule && DriveModule.createFolder) || function(){})()">' + escapeHtml(driveT("drive-new-folder", "New Folder")) + '</button>'
            + '</div>'
            + '</div>';
        return;
    }
    const folders = files.filter(function(f) { return f.is_dir; }).sort(function(a, b) { return a.name.localeCompare(b.name); });
    const regularFiles = files.filter(function(f) { return !f.is_dir; }).sort(function(a, b) { return a.name.localeCompare(b.name); });
    const sorted = [].concat(folders).concat(regularFiles);
    if (pageOptions.append) {
        var list = content.querySelector(viewMode === "grid" ? ".file-grid" : ".file-list");
        if (list) {
            list.insertAdjacentHTML("beforeend", sorted.map(function(f) {
                return viewMode === "grid" ? renderFileCard(f) : renderFileRow(f);
            }).join(""));
            renderDrivePageActions(content, pageOptions);
            bindFileEvents();
            updateSelectionBar();
            return;
        }
    }
    if (viewMode === "grid") {
        content.innerHTML = '<div class="file-grid">' + sorted.map(function(f) { return renderFileCard(f); }).join("") + '</div>';
    } else {
        content.innerHTML = '<div class="file-list"><div class="file-list-header"><div class="file-col file-name-col">' + escapeHtml(driveT("drive-state-name", "Name")) + '</div><div class="file-col file-modified-col">' + escapeHtml(driveT("drive-modified", "Modified")) + '</div><div class="file-col file-size-col">' + escapeHtml(driveT("drive-size", "Size")) + '</div><div class="file-col file-actions-col"></div></div>' + sorted.map(function(f) { return renderFileRow(f); }).join("") + '</div>';
    }
    renderDrivePageActions(content, pageOptions);
    bindFileEvents();
    updateSelectionBar();
}

function drivePageLabel(key, fallback) {
    return typeof gbT === "function" ? gbT(key, fallback) : fallback;
}

function renderDrivePageActions(content, options) {
    if (!content || typeof content.querySelector !== "function" || !document.createElement) return;
    var previous = content.querySelector(".drive-page-actions");
    if (previous && previous.remove) previous.remove();
    var pageOptions = options || {};
    if (!pageOptions.hasMore && !pageOptions.loading && !pageOptions.error) return;
    var box = document.createElement("div");
    box.className = "drive-page-actions";
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    if (pageOptions.loading) {
        box.textContent = drivePageLabel("drive-loading-files", "Loading files...");
    } else if (pageOptions.error) {
        var retry = document.createElement("button");
        retry.type = "button";
        retry.className = "btn-secondary";
        retry.textContent = drivePageLabel("action-retry", "Retry");
        retry.addEventListener("click", function() { loadMoreFiles(); });
        box.appendChild(retry);
    } else if (pageOptions.hasMore) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "btn-secondary";
        button.textContent = drivePageLabel("drive-load-more", "Load more");
        button.addEventListener("click", function() { loadMoreFiles(); });
        box.appendChild(button);
    }
    content.appendChild(box);
}

function driveClassificationAttributes(file) {
    // #3718 — a listing that carries the source classification emits the same
    // dataset the shared policy decorates. No classification means no
    // attribute: the thumbnail stays unlabeled, never an implicit default.
    var source = file && file.classification;
    if (!source) return "";
    var level = typeof source === "string"
        ? source
        : (source.level || source.classificationLevel || source.sensitivity || "");
    if (!level) return "";
    var attrs = ' data-classification="' + escapeHtml(level) + '"';
    if (typeof source === "object") {
        var label = source.label || source.classificationLabel || source.sensitivityLabel || "";
        if (label) attrs += ' data-classification-label="' + escapeHtml(label) + '"';
        var watermark = source.watermark || source.watermarkText || "";
        if (watermark) attrs += ' data-watermark="' + escapeHtml(watermark) + '"';
    }
    return attrs;
}

var DRIVE_FORMAT_CATEGORY_TEXT = {
    archive: "Archive", document: "Document", spreadsheet: "Spreadsheet",
    presentation: "Presentation", image: "Image", audio: "Audio", video: "Video",
    code: "Code", data: "Data", config: "Configuration", font: "Font",
    email: "Email", calendar: "Calendar", contact: "Contact",
    "disk-image": "Disk image", installer: "Installer", executable: "Executable",
    database: "Database", "3d": "3D model", cad: "CAD", text: "Text", unknown: "Unknown"
};

function driveFormatInfoForFile(name, isDir) {
    if (isDir) return null;
    var registry = window.DriveFormatRegistry;
    return registry && typeof registry.badgeForName === "function"
        ? registry.badgeForName(name || "") : null;
}

function driveFormatCategoryText(info) {
    if (!info) return "";
    var category = info.category || "unknown";
    var key = "drive-format-category-" + String(category).replace(/[^a-z0-9]+/gi, "-").toLowerCase();
    var fallback = DRIVE_FORMAT_CATEGORY_TEXT[category] || "Unknown";
    return typeof gbT === "function" ? gbT(key, fallback) : fallback;
}

function driveFormatAttributes(file) {
    if (!file || file.is_dir) return "";
    var info = driveFormatInfoForFile(file.name, false);
    if (!info) return "";
    var attrs = ' data-format-id="' + escapeHtml(info.format ? info.format.id : "unknown") + '"';
    attrs += ' data-format-category="' + escapeHtml(info.category || "unknown") + '"';
    if (info.format && info.format.mime && info.format.mime[0]) {
        attrs += ' data-format-mime="' + escapeHtml(info.format.mime[0]) + '"';
    }
    attrs += ' data-format-name="' + escapeHtml(info.title || "") + '"';
    return attrs;
}

function renderFileCard(file) {
    var iconClass = file.is_dir ? "folder" : getFileTypeClass(file.name);
    var iconSvg = file.is_dir ? getFolderIcon() : getFileIcon(file.name);
    var sizeText = file.is_dir ? "" : formatFileSize(file.size);
    var provenance = file.bucket
        ? (parseLocalBucket(file.bucket) ? "Local" : escapeHtml(file.bucket))
        : "";
    var formatInfo = driveFormatInfoForFile(file.name, file.is_dir);
    var categoryText = driveFormatCategoryText(formatInfo);
    var mimeText = formatInfo && formatInfo.format && formatInfo.format.mime
        ? escapeHtml(formatInfo.format.mime[0] || "") : "";
    var metaText = [categoryText, mimeText, sizeText, provenance].filter(Boolean).join(" \u00B7 ");
    var checked = selectedFiles.has(file.path) ? "checked" : "";
    var selected = selectedFiles.has(file.path) ? "selected" : "";
    var kbTag = file.is_kb ? '<span class="kb-tag ' + (file.is_public ? "public" : "private") + '" title="' + (file.is_public ? "Public KB" : "Restricted KB") + '">KB</span>' : "";
    return '<div class="file-card ' + selected + '" data-path="' + escapeHtml(file.path) + '" data-name="' + escapeHtml(file.name) + '" data-bucket="' + escapeHtml(file.bucket || "") + '" data-type="' + (file.is_dir ? "folder" : "file") + '" data-size="' + (file.size || 0) + '"' + driveClassificationAttributes(file) + driveFormatAttributes(file) + '><input type="checkbox" class="file-checkbox" ' + checked + ' onchange="DriveModule.toggleSelection(\'' + escapeJs(file.path) + '\')"><div class="file-card-preview ' + iconClass + '">' + iconSvg + kbTag + '</div><div class="file-card-info"><div class="file-card-name" title="' + escapeHtml(file.name) + '">' + escapeHtml(file.name) + '</div><div class="file-card-meta">' + metaText + '</div></div></div>';
}

function renderFileRow(file) {
    var iconSvg = file.is_dir ? getFolderIcon() : getFileIcon(file.name);
    var sizeText = file.is_dir ? "\u2014" : formatFileSize(file.size);
    var modifiedText = file.bucket && !parseLocalBucket(file.bucket)
        ? escapeHtml(file.bucket) + (file.is_dir ? "" : "")
        : (file.modified ? formatDate(file.modified) : "\u2014");
    var checked = selectedFiles.has(file.path) ? "checked" : "";
    var selected = selectedFiles.has(file.path) ? "selected" : "";
    var downloadIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" y1="15" x2="12" y2="3"></line></svg>';
    var moreIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="1"></circle><circle cx="19" cy="12" r="1"></circle><circle cx="5" cy="12" r="1"></circle></svg>';
    var downloadBtn = !file.is_dir
        ? '<button class="btn-icon-sm" title="' + escapeHtml(driveT("drive-download", "Download")) + '" onclick="event.stopPropagation(); DriveModule.downloadFile(\'' + escapeJs(file.path) + '\', \'' + escapeJs(file.bucket || '') + '\')">' + downloadIcon + '</button>'
        : '';
    var starred = !!(window._starredPaths && window._starredPaths[file.path]) ||
        sessionStorage.getItem("drive-tab") === "starred";
    var starBtn = '<button class="btn-icon-sm star-btn' + (starred ? " active" : "") +
        '" data-star-path="' + escapeHtml(file.path) + '"' +
        ' data-star-bucket="' + escapeHtml(file.bucket || "") + '"' +
        ' data-starred="' + (starred ? "1" : "0") + '"' +
        ' title="' + escapeHtml(starred ? driveT("drive-unstar-action", "Unstar") : driveT("drive-star-action", "Star")) + '"' +
        ' onclick="event.stopPropagation(); DriveModule.toggleStarFromButton(this)">' +
        (starred ? "\u2605" : "\u2606") + '</button>';
    var kbTag = file.is_kb ? '<span class="kb-tag ' + (file.is_public ? "public" : "private") + '" title="' + (file.is_public ? "Public KB" : "Restricted KB") + '">' + (file.is_public ? "\uD83D\uDD13" : "\uD83D\uDD12") + ' KB</span>' : '';
    var formatInfo = driveFormatInfoForFile(file.name, file.is_dir);
    var formatChip = formatInfo
        ? '<span class="drive-format-chip" title="' + escapeHtml(formatInfo.title || "") + '">' + escapeHtml(driveFormatCategoryText(formatInfo)) + '</span>'
        : '';
    return '<div class="drive-file-item has-more ' + (file.is_dir ? "folder" : "") + ' ' + selected + '" data-path="' + escapeHtml(file.path) + '" data-name="' + escapeHtml(file.name) + '" data-bucket="' + escapeHtml(file.bucket || "") + '" data-type="' + (file.is_dir ? "folder" : "file") + '" data-size="' + (file.size || 0) + '"' + driveClassificationAttributes(file) + driveFormatAttributes(file) + '><div class="file-col file-name-col"><input type="checkbox" class="file-checkbox" ' + checked + ' onclick="event.stopPropagation()" onchange="DriveModule.toggleSelection(\'' + escapeJs(file.path) + '\')">' + iconSvg + '<span class="file-item-name" title="' + escapeHtml(file.name) + '">' + escapeHtml(file.name) + '</span>' + formatChip + kbTag + '</div><div class="file-col file-modified-col">' + modifiedText + '</div><div class="file-col file-size-col">' + sizeText + '</div><div class="file-col file-actions-col">' + starBtn + downloadBtn + '<button type="button" class="btn-icon-sm drive-more-btn" title="' + escapeHtml(driveT("label-more", "More")) + '" onclick="event.stopPropagation(); DriveModule.showContextMenuFor(event, \'' + escapeJs(file.path) + '\')">' + moreIcon + '</button></div></div>';
}

function bindFileEvents() {
    var content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    if (content._driveBound) return;
    content._driveBound = true;
    content.addEventListener("click", function(e) {
        var item = e.target.closest(".file-card, .drive-file-item");
        if (!item) return;
        if (e.target.closest(".file-checkbox") || e.target.closest(".btn-icon-sm")) return;
        toggleSelection(item.dataset.path);
    });
    content.addEventListener("dblclick", function(e) {
        var item = e.target.closest(".file-card, .drive-file-item");
        if (!item) return;
        if (e.target.closest(".file-checkbox")) return;
        var path = item.dataset.path;
        var type = item.dataset.type;
        var hitBucket = item.dataset.bucket || "";
        if (parseLocalBucket(hitBucket)) {
            if (type === "folder") loadFiles(path, hitBucket);
            else previewFile(path, hitBucket);
            return;
        }
        if (hitBucket && hitBucket !== getEffectiveBucket()) {
            currentBucket = hitBucket;
            currentGborgBucket = hitBucket.indexOf(".gborg") > 0 ? hitBucket : null;
            currentGborgBranch = currentGborgBucket
                ? hitBucket.replace(".gborg", "")
                : null;
            updateBucketSelector();
        }
        if (type === "folder") loadFiles(path, hitBucket || getEffectiveBucket());
        else if (isPreviewable(path)) previewFile(path, hitBucket || getEffectiveBucket());
        else openFile(path, hitBucket || getEffectiveBucket());
    });
}

function toggleSelection(path) {
    if (selectedFiles.has(path)) selectedFiles.delete(path);
    else selectedFiles.add(path);
    var el = document.querySelector('[data-path="' + CSS.escape(path) + '"]');
    if (el) {
        el.classList.toggle("selected", selectedFiles.has(path));
        var checkbox = el.querySelector(".file-checkbox");
        if (checkbox) checkbox.checked = selectedFiles.has(path);
    }
    updateSelectionBar();
}

function selectAll() {
    document.querySelectorAll(".file-card, .drive-file-item").forEach(function(el) {
        selectedFiles.add(el.dataset.path);
        el.classList.add("selected");
        var checkbox = el.querySelector(".file-checkbox");
        if (checkbox) checkbox.checked = true;
    });
    updateSelectionBar();
}

function clearSelection() {
    selectedFiles.clear();
    document.querySelectorAll(".file-card.selected, .drive-file-item.selected").forEach(function(el) {
        el.classList.remove("selected");
        var checkbox = el.querySelector(".file-checkbox");
        if (checkbox) checkbox.checked = false;
    });
    updateSelectionBar();
}

function updateSelectionBar() {
    const bar = document.getElementById("selection-bar");
    const countEl = document.getElementById("selected-count");
    if (bar) bar.style.display = selectedFiles.size > 0 ? "flex" : "none";
    if (countEl) countEl.textContent = selectedFiles.size;
}

function driveBreadcrumbRootTarget() {
    if (parseLocalBucket(currentBucket)) {
        return {
            label: typeof gbT === "function" ? gbT("nav-home", "Home") : "Home",
            path: "",
        };
    }
    if (typeof currentTab !== "undefined" && currentTab === "myfiles") {
        var myFilesPath = typeof buildPathMyFiles === "function" ? buildPathMyFiles() : "";
        return {
            label: typeof gbT === "function" ? gbT("drive-my-files", "My Files") : "My Files",
            path: myFilesPath || "",
        };
    }
    if (currentGborgBucket && currentGborgBranch) {
        return { label: currentGborgBranch, path: "" };
    }
    return {
        label: typeof gbT === "function" ? gbT("drive-my-drive", "My Drive") : "My Drive",
        path: "",
    };
}

function updateBreadcrumb() {
    const breadcrumb = document.querySelector(".breadcrumb, .drive-breadcrumb");
    if (!breadcrumb) return;
    const parts = currentPath ? currentPath.split("/").filter(Boolean) : [];
    const root = driveBreadcrumbRootTarget();

    var html = '<button class="breadcrumb-item" onclick="DriveModule.loadFiles(\'' + escapeJs(root.path) + '\', \'' + escapeJs(currentBucket) + '\')">' + escapeHtml(root.label) + '</button>';
    var cumulativePath = "";
    parts.forEach(function(part, idx) {
        cumulativePath += (cumulativePath ? "/" : "") + part;
        var isLast = idx === parts.length - 1;
        html += '<span class="breadcrumb-sep">/</span>';
        html += isLast
            ? '<span class="breadcrumb-current">' + escapeHtml(part) + '</span>'
            : '<button class="breadcrumb-item" onclick="DriveModule.loadFiles(\'' + escapeJs(cumulativePath) + '\', \'' + escapeJs(currentBucket) + '\')">' + escapeHtml(part) + '</button>';
    });
    breadcrumb.innerHTML = html;
}

function basename(path) {
    var parts = path.split("/").filter(Boolean);
    return parts.length > 0 ? parts[parts.length - 1] : path;
}

function renderSharedList(rows) {
    const el = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!el) return;
    if (!rows || rows.length === 0) {
        el.innerHTML = '<div class="empty-state"><svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"></path><circle cx="9" cy="7" r="4"></circle></svg><h3>' + escapeHtml(driveT("drive-state-no-shared-folders-yet", "No shared folders yet")) + '</h3><p>' + escapeHtml(driveT("drive-shared-empty-desc", "Files shared with you appear here. Share one of yours to start a review.")) + '</p></div>';
        return;
    }
    var html = '<table class="shares-table"><thead><tr><th>' + escapeHtml(driveT("drive-state-name", "Name")) + '</th><th>' + escapeHtml(driveT("drive-shared-owner-heading", "Owner")) + '</th><th>' + escapeHtml(driveT("drive-shared-path-heading", "Path")) + '</th><th>' + escapeHtml(driveT("drive-shared-permissions-heading", "Permissions")) + '</th><th>' + escapeHtml(driveT("drive-shared-actions-heading", "Actions")) + '</th></tr></thead><tbody>';
    for (var i = 0; i < rows.length; i++) {
        var r = rows[i];
        var name = basename(r.path);
        html += '<tr data-share-id="' + escapeHtml(r.id) + '">'
            + '<td class="file-name-col"><span class="share-icon">&#128193;</span>' + escapeHtml(name) + '</td>'
            + '<td>' + escapeHtml(r.owner_id) + '</td>'
            + '<td><code>' + escapeHtml(r.bucket + "/" + r.path) + '</code></td>'
            + '<td><span class="perm-badge perm-' + escapeHtml(r.permissions) + '">' + escapeHtml(r.permissions) + '</span></td>'
            + '<td><button type="button" class="btn-primary-sm"'
            + ' data-share-permission="' + escapeHtml(r.permissions || "") + '"'
            + ' data-share-bucket="' + escapeHtml(r.bucket || "") + '"'
            + ' data-share-path="' + escapeHtml(r.path || "") + '">' + escapeHtml(driveT("drive-open", "Open")) + '</button></td>'
            + '</tr>';
    }
    html += '</tbody></table>';
    el.innerHTML = html;
    bindSharedListEvents(el);
}

function bindSharedListEvents(el) {
    if (!el || el._driveSharesBound) return;
    el._driveSharesBound = true;
    el.addEventListener("click", function (event) {
        var button = event.target.closest("[data-share-path]");
        if (!button || !el.contains(button)) return;
        event.preventDefault();
        event.stopPropagation();
        // Read grants are scoped to Drive. Editors may require broader bucket access.
        if (button.dataset.sharePermission === "read") {
            var bucket = button.dataset.shareBucket || "";
            previewFile(button.dataset.sharePath, bucket, bucket.endsWith(".gborg") ? "bot" : "user", true);
            return;
        }
        openSharedFile(button.dataset.shareBucket || "", button.dataset.sharePath || "");
    });
}

function openSharedFile(bucket, path) {
    currentBucket = bucket;
    currentPath = path;
    // #3207 — the row carries the owner's bucket; pass it explicitly so a
    // workspace bucket remembered from another tab cannot override it.
    openFile(path, bucket || undefined);
}
