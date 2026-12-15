"use strict";

/*
 * #3770 — single and batch file upload for the operator's own Drive.
 *
 * Every upload captures its folder once (bucket/path/scope) and keeps that
 * binding for the whole wave. A failed wave offers Retry, which repeats the
 * captured folder instead of the folder currently on screen. The target list
 * lives in 01_state.js so loadFiles can explain a folder switch while the
 * upload is still running.
 */

function uploadFailureReason(err) {
    if (!err) return "unknown error";
    var detail = (err.body && (err.body.message || err.body.error)) || err.message || "request failed";
    return err.status ? "HTTP " + err.status + ": " + detail : detail;
}

var DRIVE_UPLOAD_BODY_MAX = 100 * 1024 * 1024;

function overDriveUploadLimit(file, filePath) {
    if (!file) return false;
    var path = filePath || ((currentPath ? currentPath + "/" : "") + (file.name || ""));
    return Math.ceil(file.size / 3) * 4 + path.length * 4 + 1024 > DRIVE_UPLOAD_BODY_MAX;
}

function ensureUploadFailureStyles() {
    if (document.getElementById("gb-drive-upload-failures-css")) return;
    var link = document.createElement("link");
    link.id = "gb-drive-upload-failures-css";
    link.rel = "stylesheet";
    link.href = "/suite/drive/styles/upload-failures.css";
    (document.head || document.documentElement).appendChild(link);
}

async function uploadFiles(files, target) {
    var uploadTarget = target || {
        bucket: getEffectiveBucket(),
        path: currentPath || "",
        scope: currentScope,
    };
    var bucket = uploadTarget.bucket;
    var basePath = uploadTarget.path || "";
    var scope = uploadTarget.scope || "user";
    var total = files.length;
    var uploaded = 0;
    var failed = 0;
    var failedFiles = [];
    var failures = [];
    var progressEl = showUploadProgress(total);
    var keepTarget = false;
    beginDriveUploadTarget(uploadTarget);
    try {
        for (var fi = 0; fi < files.length; fi++) {
            var originalFile = files[fi];
            var fileName = (originalFile && originalFile.name) || "file";
            var plannedPath = basePath ? basePath + "/" + fileName : fileName;
            if (overDriveUploadLimit(originalFile, plannedPath)) {
                failed++;
                failedFiles.push(originalFile);
                failures.push({ name: fileName, reason: formatFileSize(originalFile.size) + " " +
                    gbT("drive-file-too-big", "exceeds the 75 MB per-file Drive limit") });
                updateUploadProgress(progressEl, fi, total, fileName);
                continue;
            }
            var file = originalFile;
            try {
                if (typeof window.compressImageForUpload === "function") {
                    file = await window.compressImageForUpload(originalFile);
                } else if (typeof compressImageForUpload === "function") {
                    file = await compressImageForUpload(originalFile);
                }
            } catch (_) {
                file = originalFile;
            }
            updateUploadProgress(progressEl, fi, total, (file && file.name) || originalFile.name);
            try {
                const content = await readFileAsBase64(file);
                var filePath = basePath ? basePath + "/" + file.name : file.name;
                var queueId = bucket + ":" + filePath;
                if (typeof gbcQueueRemember === "function") await gbcQueueRemember({
                    id: queueId, bucket: bucket, path: filePath, name: file.name,
                    size: file.size, content: content, scope: scope, at: Date.now(),
                });
                await apiRequest("/write", { method: "POST", body: JSON.stringify({
                    bucket: bucket, path: filePath, content: content, scope: scope,
                }) });
                if (typeof gbcQueueForget === "function") await gbcQueueForget(queueId);
                uploaded++;
            } catch (err) {
                console.error("Upload error for " + (file && file.name ? file.name : originalFile.name) + ":", err);
                failed++;
                failedFiles.push(originalFile);
                failures.push({ name: fileName, reason: uploadFailureReason(err) });
            }
        }
        if (failed === 0) {
            hideUploadProgress(progressEl);
            showNotification("Uploaded " + uploaded + " file(s)", "success");
        } else {
            showUploadFailures(progressEl, uploaded, total, failures, failedFiles, uploadTarget);
            /* Keep the failed binding until Retry, Close or the timeout so a
               switch before Retry can explain that the destination is fixed. */
            keepTarget = true;
            showNotification(gbT("drive-upload-summary-failed", "{done} uploaded, {failed} failed",
                { done: uploaded, failed: failed }), "warning");
        }
    } finally {
        if (!keepTarget) endDriveUploadTarget(uploadTarget);
    }
    loadFiles(currentPath, currentBucket);
}

function showUploadFailures(progressEl, uploaded, total, failures, failedFiles, uploadTarget) {
    if (!progressEl) return;
    ensureUploadFailureStyles();
    progressEl.classList.add("is-error");
    progressEl.setAttribute("role", "alert");
    progressEl.setAttribute("aria-live", "assertive");

    var label = document.getElementById("gb-upload-label");
    if (label) {
        label.removeAttribute("data-i18n");
        label.textContent = gbT("drive-upload-not-completed", "Upload not completed");
    }
    var detail = document.getElementById("gb-upload-detail");
    if (detail) detail.textContent = uploaded + " / " + total;

    var lines = failures.map(function (f) {
        return '<div class="gb-upload-reason"><span class="gb-upload-reason-name">' +
            escapeHtml(f.name || "file") + "</span>" + escapeHtml(f.reason || "") + "</div>";
    }).join("");
    if (lines && label) label.insertAdjacentHTML("afterend", '<div class="gb-upload-reasons">' + lines + "</div>");
    var released = false;
    function releaseTarget() {
        if (released) return;
        released = true;
        endDriveUploadTarget(uploadTarget);
    }

    var close = document.createElement("button");
    close.type = "button";
    close.className = "gb-upload-close";
    close.setAttribute("aria-label", gbT("drive-close", "Close"));
    close.innerHTML = (window.GBIcons ? window.GBIcons.html("close", 16) : "");
    close.addEventListener("click", function () {
        releaseTarget();
        if (progressEl && progressEl.parentNode) progressEl.remove();
    });
    progressEl.appendChild(close);
    var retry = document.createElement("button");
    retry.type = "button";
    retry.className = "gb-upload-retry";
    retry.textContent = gbT("drive-retry-failed", "Retry failed");
    retry.addEventListener("click", function () {
        /* #3770 — Retry repeats the first attempt's folder, never the folder
           the operator happens to be looking at now. */
        var retryTarget = {
            bucket: uploadTarget.bucket,
            path: uploadTarget.path,
            scope: uploadTarget.scope,
        };
        releaseTarget();
        if (progressEl && progressEl.parentNode) progressEl.remove();
        uploadFiles(failedFiles.slice(), retryTarget);
    });
    progressEl.appendChild(retry);

    setTimeout(function () {
        releaseTarget();
        if (progressEl && progressEl.parentNode) progressEl.remove();
    }, 15000);
}

function showUploadProgress(total) {
    var el = document.getElementById("gb-upload-progress");
    if (el) el.remove();
    el = document.createElement("div");
    el.id = "gb-upload-progress";
    el.setAttribute("role", "status");
    el.setAttribute("aria-live", "off");
    el.setAttribute("aria-atomic", "true");
    el.style.cssText = "position:fixed;bottom:24px;right:24px;background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);padding:14px 18px;min-width:280px;z-index:var(--z-system);box-shadow:0 8px 24px color-mix(in srgb, var(--id-overlay) 40%, transparent);";
    el.innerHTML = '<div style="color:var(--id-muted);font-size: var(--id-text-xs);margin-bottom:8px;" id="gb-upload-label" data-i18n="drive-state-preparing-upload"></div>'
        + '<div style="background:var(--id-paper);border-radius: var(--id-radius-sm);height:6px;overflow:hidden;"><div id="gb-upload-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0" style="height:100%;background:var(--id-accent);border-radius: var(--id-radius-sm);width:0%;transition:width 0.3s;"></div></div>'
        + '<div style="color:var(--id-muted);font-size: var(--id-text-xs);margin-top:6px;" id="gb-upload-detail">0 / ' + total + '</div>';
    document.body.appendChild(el);
    return el;
}

function updateUploadProgress(el, current, total, fileName) {
    if (!el) return;
    var pct = Math.round(((current) / total) * 100);
    var bar = document.getElementById("gb-upload-bar");
    var label = document.getElementById("gb-upload-label");
    var detail = document.getElementById("gb-upload-detail");
    if (bar) {
        bar.style.width = pct + "%";
        bar.setAttribute("aria-valuenow", String(pct));
        bar.setAttribute("aria-valuetext", current + " of " + total);
    }
    if (label) label.textContent = gbT("drive-str-uploading", "Uploading ") + (fileName.length > 30 ? fileName.substring(0, 27) + "..." : fileName);
    if (detail) detail.textContent = current + " / " + total;
}

function hideUploadProgress(el) {
    if (!el) return;
    var bar = document.getElementById("gb-upload-bar");
    if (bar) bar.style.width = "100%";
    var label = document.getElementById("gb-upload-label");
    if (label) label.textContent = gbT("drive-upload-complete", "Upload complete");
    setTimeout(function () { if (el.parentNode) el.remove(); }, 2000);
}
