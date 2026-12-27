"use strict";

var DRIVE_BADGE_LABEL = {
    docx: "DOC", odt: "ODT", doc: "DOC", txt: "TXT", md: "MD",
    xlsx: "XLS", xls: "XLS", ods: "ODS", csv: "CSV",
    pptx: "PPT", ppt: "PPT", jpeg: "JPG", jpg: "JPG",
    png: "PNG", gif: "GIF", webp: "WEB", svg: "SVG", pdf: "PDF"
};

var DRIVE_BADGE_TONE = {
    pdf: "danger",
    jpg: "image", jpeg: "image", png: "image", gif: "image", webp: "image", svg: "image",
    doc: "ink", odt: "ink", txt: "ink", md: "ink",
    xls: "ok", ods: "ok", csv: "ok", ppt: "ok", pptx: "ok"
};

function driveFormatBadgeInfo(name) {
    var registry = window.DriveFormatRegistry;
    if (registry && typeof registry.badgeForName === "function") {
        return registry.badgeForName(name || "");
    }
    return null;
}

function driveFileBadge(name, isDir) {
    var ext = "";
    if (!isDir && name && name.indexOf(".") > 0) {
        ext = String(name).split(".").pop().toLowerCase();
    }
    var info = isDir ? null : driveFormatBadgeInfo(name);
    var label = isDir ? "\u25A2" : (info && info.label) ||
        ((DRIVE_BADGE_LABEL[ext] || ext.slice(0, 4)).toUpperCase() || "\u00B7");
    var tone = isDir ? "" : (info && info.tone ? (DRIVE_BADGE_TONE[ext] || info.tone) : DRIVE_BADGE_TONE[ext]) || "";
    var attrs = "";
    if (info) {
        attrs += ' data-format-id="' + escapeHtml(info.format ? info.format.id : "unknown") + '"';
        attrs += ' data-format-category="' + escapeHtml(info.category || "unknown") + '"';
        attrs += ' title="' + escapeHtml(info.title || "") + '"';
        attrs += ' aria-label="' + escapeHtml((info.title || "") + " " + label) + '"';
    }
    return '<span class="drive-file-badge' + (isDir ? " drive-file-badge-dir" : "") +
        (tone ? " drive-file-badge-" + tone : "") + '"' + attrs + '>' +
        escapeHtml(label) + "</span>";
}

function driveDecorateFileBadges() {
    var content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content || !content.querySelectorAll) return;
    var rows = content.querySelectorAll(".file-card, .drive-file-item");
    for (var i = 0; i < rows.length; i++) {
        var row = rows[i];
        var name = row.getAttribute("data-name") || "";
        var isFolder = row.getAttribute("data-type") === "folder";
        var info = !isFolder ? driveFormatBadgeInfo(name) : null;
        if (info) {
            row.setAttribute("data-format-id", info.format ? info.format.id : "unknown");
            row.setAttribute("data-format-category", info.category || "unknown");
            if (info.format && info.format.mime) {
                row.setAttribute("data-format-mime", info.format.mime[0] || "");
            }
        }
        if (row.getAttribute("data-drive-badge") === "1") continue;
        row.setAttribute("data-drive-badge", "1");
        var host = row.querySelector(".file-card-preview") || row.querySelector(".file-name-col");
        if (!host) continue;
        var label = host.querySelector(".file-card-name") || host.querySelector("span:not(.kb-tag)");
        var html = driveFileBadge(row.getAttribute("data-name") || "", row.getAttribute("data-type") === "folder");
        if (label) label.insertAdjacentHTML("beforebegin", html);
        else host.insertAdjacentHTML("beforeend", html);
    }
    // #3718 — a classified row carries `data-classification` plus its authored
    // label; an unclassified row is left undecorated (the server never invents
    // a default). The shared policy owns the decision.
    if (window.GBArtifactClassification &&
        typeof window.GBArtifactClassification.decorateThumbnails === "function") {
        window.GBArtifactClassification.decorateThumbnails(content);
    }
}

if (typeof renderFiles === "function") {
    var driveBaseRenderFiles = renderFiles;
    renderFiles = function (files) {
        driveBaseRenderFiles(files);
        driveDecorateFileBadges();
    };
}

window.DriveFileBadge = { render: driveFileBadge, decorate: driveDecorateFileBadges };
