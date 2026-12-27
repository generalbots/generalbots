"use strict";


function duplicateItem(path, bucket) {
    const fileName = path.split("/").pop() || "file";
    const dot = fileName.lastIndexOf(".");
    let base, ext;
    if (dot > 0) { base = fileName.slice(0, dot); ext = fileName.slice(dot); }
    else { base = fileName; ext = ""; }
    const parent = currentPath;
    const newName = base + " (copy)" + ext;
    const newPath = parent ? parent + "/" + newName : newName;
    return apiRequest("/copy", {
        method: "POST",
        body: JSON.stringify({
            source_bucket: bucket || driveBucketForPath(path),
            source_path: path,
            dest_bucket: currentBucket || bucket || driveBucketForPath(path),
            dest_path: newPath,
            scope: currentScope,
        }),
    }).then(function() {
        showNotification(driveT("drive-duplicated-as", 'Duplicated as "{name}"', { name: newName }), "success");
        loadFiles(currentPath, currentBucket);
    }).catch(function(err) {
        showNotification(driveT("drive-duplicate-failed", "Duplicate failed: {error}", { error: humanizeError(err.message) }), "error");
    });
}

/* Mint (or reuse) a public link and copy it. The dialog-ready implementation
   lives in modules/97_file_actions.js so every Drive surface shares it. */
function copyLink(path) {
    window.GBDriveFileActions.driveApp().share({ path: path });
}

async function copyPathToClipboard(path) {
    try {
        if (!(await gbCopyText(path))) throw new Error("clipboard unavailable");
        showNotification(driveT("drive-path-copied", "Path copied"), "success");
    } catch (err) {
        showNotification(driveT("drive-copy-path-failed", "Copy path failed: {error}", { error: humanizeError(err.message) }), "error");
    }
}

async function pasteInto(folderPath) {
    if (clipboardFiles.length === 0) return;
    const operation = clipboardOperation;
    var processed = 0;
    var failed = [];
    var destBucket = driveBucketForPath(folderPath) || getEffectiveBucket() || currentBucket;
    for (const sourcePath of clipboardFiles) {
        const fileName = sourcePath.split("/").pop();
        const destPath = folderPath ? folderPath + "/" + fileName : fileName;
        try {
            const endpoint = operation === "copy" ? "/copy" : "/move";
            var sourceBucket = clipboardFileBuckets[sourcePath] || driveBucketForPath(sourcePath) || getEffectiveBucket();
            await apiRequest(endpoint, {
                method: "POST",
                body: JSON.stringify({
                    source_bucket: sourceBucket,
                    source_path: sourcePath,
                    dest_bucket: destBucket,
                    dest_path: destPath,
                    scope: currentScope,
                }),
            });
            processed++;
        } catch (err) {
            failed.push(sourcePath);
            console.error("Failed to " + operation + " " + sourcePath + ":", err);
        }
    }
    // A cut stays pending for the entries that failed so the user can retry.
    if (operation === "cut") {
        if (failed.length) {
            clipboardFiles = failed.slice();
            clipboardOperation = "cut";
        } else {
            clipboardFiles = [];
            clipboardOperation = null;
        }
    }
    var summary = operation === "copy"
        ? driveT("drive-clipboard-copied", "Copied {count} item(s)", { count: processed })
        : driveT("drive-clipboard-moved", "Moved {count} item(s)", { count: processed });
    if (failed.length) {
        showNotification(summary + "; " + driveT("drive-clipboard-paste-failed", "{count} item(s) failed and were kept for retry", { count: failed.length }), "error");
    } else {
        showNotification(summary, "success");
    }
    loadFiles(currentPath, currentBucket);
}

async function askAIOnFile(path) {
    const mountGeneration = driveMountGeneration;
    try {
        if (window.loadDriveFeature) await window.loadDriveFeature("ai");
    } catch (err) {
        showNotification(driveT("app-service-unavailable", "Service unavailable"), "error");
        return;
    }
    if (mountGeneration !== driveMountGeneration) return;
    if (window.DriveAI && typeof window.DriveAI.openWithFile === "function") {
        window.DriveAI.openWithFile(path);
    } else if (window.DriveModule && typeof window.DriveModule.showAIPanel === "function") {
        window.DriveModule.showAIPanel();
        if (window.DriveModule.setAIFile) window.DriveModule.setAIFile(path);
    }
}

function openComments(path) {
    if (window.DriveComments && typeof window.DriveComments.open === "function") {
        window.DriveComments.open(path);
    }
}

/* #4267 — the Drive entry uses the same shared MPP capability check as the
 * Project desktop and mobile pickers and opens the preview-before-commit flow. */
function openMicrosoftProjectFromDrive(path, bucket) {
    if (!window.GBProjectMpp || typeof window.GBProjectMpp.canOpen !== "function" ||
        !window.GBProjectMpp.canOpen(path)) {
        showNotification(driveT("project-import-mpp-unsupported",
            "Native Microsoft Project (.mpp) files cannot be read here. In Microsoft Project, choose File > Save As > XML, then choose Open again. No project was created."), "error");
        return;
    }
    openFile(path, bucket);
}

function uploadClipboardFiles(fileList) {
    const files = Array.from(fileList).filter(function(f) { return f && f.size > 0; });
    if (files.length === 0) return;
    showNotification(driveT("drive-uploading-pasted", "Uploading {count} pasted file(s)...", { count: files.length }), "info");
    files.forEach(function(file) {
        const reader = new FileReader();
        reader.onload = function() {
            apiRequest("/write", {
                method: "POST",
                body: JSON.stringify({
                    bucket: currentBucket || getEffectiveBucket(),
                    path: currentPath ? currentPath + "/" + file.name : file.name,
                    content: String(reader.result).split(",")[1] || reader.result,
                    scope: currentScope,
                }),
            }).then(function() {
                showNotification(driveT("drive-uploaded-name", "Uploaded {name}", { name: file.name }), "success");
                loadFiles(currentPath, currentBucket);
            }).catch(function(err) {
                showNotification(driveT("drive-upload-failed-for", "Upload failed for {name}: {error}", { name: file.name, error: humanizeError(err.message) }), "error");
            });
        };
        reader.readAsDataURL(file);
    });
}

function compressSelectionToZip(path) {
    if (!path) return null;
    if (window.DriveArchiveActions && typeof window.DriveArchiveActions.compressFromMenu === "function") {
        var isFolder = false;
        try {
            var selector = '[data-path="' + String(path).replace(/["\\]/g, "\\$&") + '"]';
            var row = document.querySelector(selector);
            isFolder = !!(row && row.dataset && row.dataset.type === "folder");
        } catch (e) { /* selector fallback */ }
        var bucket = driveBucketForPath(path) || getEffectiveBucket();
        return window.DriveArchiveActions.compressFromMenu(path, bucket, isFolder);
    }
    return null;
}

function compressToZip(path) {
    return compressSelectionToZip(path);
}

function shareFolder(path, bucket) {
    var folderName = path.split("/").pop() || "folder";
    var modal = document.getElementById("share-folder-modal");
    if (modal) modal.remove();
    modal = document.createElement("div");
    modal.id = "share-folder-modal";
    modal.style.cssText = "position:fixed;top:0;left:0;width:100%;height:100%;background:color-mix(in srgb, var(--id-paper) 85%, transparent);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);backdrop-filter:blur(8px);";
    var container = document.createElement("div");
    container.style.cssText = "background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:90%;max-width:480px;padding:24px;box-shadow:0 25px 50px -12px color-mix(in srgb, var(--id-overlay) 50%, transparent);";

    var header = document.createElement("div");
    header.style.cssText = "display:flex;justify-content:space-between;align-items:center;margin-bottom:16px;";
    var title = document.createElement("h3");
    title.style.cssText = "margin:0;color:var(--id-muted);font-size:1.25rem;";
    title.textContent = driveT("drive-share-folder-title", 'Share folder "{name}"', { name: folderName });
    var close = document.createElement("button");
    close.type = "button";
    close.setAttribute("aria-label", driveT("action-close", "Close"));
    close.style.cssText = "background:none;border:none;color:var(--id-muted);font-size: var(--id-text-3xl);cursor:pointer;";
    close.innerHTML = (window.GBIcons ? window.GBIcons.html("close", 22) : "");
    close.addEventListener("click", function () { modal.remove(); });
    header.appendChild(title);
    header.appendChild(close);

    var form = document.createElement("form");
    form.id = "share-folder-form";
    form.style.cssText = "display:flex;flex-direction:column;gap:12px;";

    var emailLabel = document.createElement("label");
    emailLabel.textContent = driveT("drive-recipient-email", "Recipient email");
    emailLabel.style.cssText = "color:var(--id-muted);font-size: var(--id-text-xs);";
    var email = document.createElement("input");
    email.type = "email";
    email.name = "email";
    email.required = true;
    email.placeholder = driveT("drive-share-recipient-placeholder", "Email or username");
    email.style.cssText = "width:100%;padding:8px 10px;border-radius: var(--id-radius-sm);border:1px solid var(--id-line);background:var(--id-paper);color:var(--id-muted);";

    var roleLabel = document.createElement("label");
    roleLabel.textContent = driveT("drive-permission", "Permission");
    roleLabel.style.cssText = "color:var(--id-muted);font-size: var(--id-text-xs);";
    var role = document.createElement("select");
    role.name = "permission";
    role.id = "share-role";
    role.style.cssText = "width:100%;padding:8px 10px;border-radius: var(--id-radius-sm);border:1px solid var(--id-line);background:var(--id-paper);color:var(--id-muted);";
    [ ["read", driveT("drive-can-view", "Can view")], ["write", driveT("drive-can-edit", "Can edit")] ].forEach(function (option) {
        var item = document.createElement("option");
        item.value = option[0];
        item.textContent = option[1];
        role.appendChild(item);
    });

    var status = document.createElement("p");
    status.id = "share-folder-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.style.cssText = "margin:0;font-size: var(--id-text-xs);color:var(--id-muted);";

    var actions = document.createElement("div");
    actions.style.cssText = "display:flex;justify-content:flex-end;gap:8px;";
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = driveT("action-close", "Close");
    cancel.style.cssText = "background:var(--id-surface-solid);border:none;border-radius: var(--id-radius-sm);color:var(--id-muted);padding:8px 16px;cursor:pointer;font-size: var(--id-text-xs);";
    cancel.addEventListener("click", function () { modal.remove(); });
    var submit = document.createElement("button");
    submit.type = "submit";
    submit.textContent = driveT("action-share", "Share");
    submit.style.cssText = "background:var(--id-accent);border:none;border-radius: var(--id-radius-sm);color:var(--id-muted);padding:8px 16px;cursor:pointer;font-size: var(--id-text-xs);";
    actions.appendChild(cancel);
    actions.appendChild(submit);

    form.appendChild(emailLabel);
    form.appendChild(email);
    form.appendChild(roleLabel);
    form.appendChild(role);
    form.appendChild(status);
    form.appendChild(actions);
    form.addEventListener("submit", function (event) {
        event.preventDefault();
        var recipient = email.value.trim();
        if (!recipient) return;
        submit.disabled = true;
        status.textContent = driveT("drive-sharing", "Sharing…");
        apiRequest("/share", {
            method: "POST",
            body: JSON.stringify({
                bucket: bucket,
                path: path,
                recipient_id: recipient,
                permissions: role.value,
                scope: currentScope || "user"
            })
        }).then(function () {
            var roleText = role.value === "write"
              ? driveT("drive-can-edit", "Can edit")
              : driveT("drive-can-view", "Can view");
            status.textContent = driveT(
              "drive-shared-with",
              "Shared with {recipient} as {role}.",
              { recipient: recipient, role: roleText }
            );
            email.value = "";
            if (typeof loadFiles === "function") loadFiles();
        }).catch(function (err) {
            status.textContent = err && err.body && err.body.error
                ? humanizeError(err.body.error)
                : driveT("drive-share-failed-generic", "Could not share the folder.");
        }).then(function () {
            submit.disabled = false;
        });
    });

    container.appendChild(header);
    container.appendChild(form);
    modal.appendChild(container);
    modal.addEventListener("click", function (e) { if (e.target === modal) modal.remove(); });
    document.body.appendChild(modal);
    email.focus();
}

var _cachedRecentFiles = [];
function getRecentFileNames() { return _cachedRecentFiles; }
function cacheRecentFiles(files) {
    if (!Array.isArray(files)) return;
    _cachedRecentFiles = files.map(function (f) {
        return { name: f.name || f.key || "", path: f.path || f.key || "", size: f.size || 0 };
    }).slice(0, 30);
    window.__driveRecentFiles = _cachedRecentFiles;
}
