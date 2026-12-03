/* Drive Module v2.0 — 11 External Drives */
"use strict";

// OneDrive and Google Drive accounts connected by this tenant. The listing is
// mirrored server-side (metadata only); the bytes are streamed from the
// provider on download, so a connected account never doubles our storage.

const EXT_BASE = "/api/external-drives";

let externalConnections = [];
let externalProvider = null;   // provider currently being browsed, or null for the account list

async function extApiRequest(endpoint, options = {}) {
    if (window.ApiClient) {
        return await window.ApiClient.request(EXT_BASE + endpoint, options);
    }
    const headers = { "Content-Type": "application/json" };
    const token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token");
    if (token) headers["Authorization"] = "Bearer " + token;
    const response = await fetch(EXT_BASE + endpoint, {
        headers: Object.assign({}, headers, options.headers || {}),
        ...options,
    });
    if (!response.ok) {
        const error = await response.json().catch(function () { return { error: "HTTP " + response.status }; });
        throw new Error(error.error || "Request failed");
    }
    return response.json();
}

function extContent() {
    return document.getElementById("drive-content") || document.getElementById("file-grid");
}

function extEscape(value) {
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

// Render the connection cards: one per provider, with its state and actions.
function renderExternalConnections() {
    var content = extContent();
    if (!content) return;
    if (!externalConnections.length) {
        content.innerHTML = '<div class="empty-state"><h3 data-i18n="drive-state-no-external-drive-configured"></h3></div>';
        return;
    }
    var cards = externalConnections.map(function (p) {
        var actions;
        // #2047 — a connected account that never consented to a write scope can
        // still be browsed, but saving needs the consent flow again.
        var needsWriteGrant = p.connected && !p.can_write && p.configured;
        if (p.connected) {
            actions =
                (needsWriteGrant
                    ? '<button class="btn-primary-full" data-ext-action="connect" data-provider="' + extEscape(p.provider) + '">Grant write access</button>'
                    : '') +
                '<button class="btn-secondary-full" data-ext-action="browse" data-provider="' + extEscape(p.provider) + '">Browse files</button>' +
                '<button class="btn-secondary-full" data-ext-action="sync" data-provider="' + extEscape(p.provider) + '">Sync now</button>' +
                '<button class="btn-secondary-full" data-ext-action="disconnect" data-provider="' + extEscape(p.provider) + '">Disconnect</button>';
        } else if (p.configured) {
            actions = '<button class="btn-primary-full" data-ext-action="connect" data-provider="' + extEscape(p.provider) + '">Connect ' + extEscape(p.display_name) + "</button>";
        } else {
            actions = '<div class="storage-detail">No OAuth client is configured for this provider on this deployment.</div>';
        }
        var lastSync = p.last_sync ? formatDate(p.last_sync) : "never";
        var error = p.last_error ? '<div class="storage-detail" style="color:var(--danger)">' + extEscape(p.last_error) + "</div>" : "";
        // #1643 — the connected card lists the scopes actually granted and who
        // can see the mirrored metadata, not a generic "connected" badge.
        var granted = Array.isArray(p.scopes) && p.scopes.length ? p.scopes : [];
        var scopeBlock = granted.length
            ? '<div class="storage-detail">Granted scopes: ' +
              granted.map(function (scope) { return '<code>' + extEscape(scope) + '</code>'; }).join(", ") +
              "</div>" +
              '<div class="storage-detail">Visibility: ' + extEscape(p.visibility || "private") +
              (p.consented_at ? " &middot; consented " + extEscape(formatDate(p.consented_at)) : "") +
              "</div>"
            : (p.connected
                ? '<div class="storage-detail">No scope snapshot was recorded for this legacy connection.</div>'
                : '<div class="storage-detail">Will request: ' +
                  (Array.isArray(p.requested_scopes) ? p.requested_scopes.join(", ") : "") +
                  '</div>');
        return (
            '<div class="drive-card" data-provider-card="' + extEscape(p.provider) + '">' +
            '<h3>' + extEscape(p.display_name) + "</h3>" +
            '<div class="storage-detail">' + p.file_count + " file(s) mirrored &middot; last sync " + extEscape(lastSync) + "</div>" +
            '<div class="storage-detail">status: ' + extEscape(p.status) + "</div>" +
            (p.connected
                ? '<div class="storage-detail">' +
                  (p.can_write
                      ? "Write access: enabled — the chat can save artifacts here."
                      : "Write access: not granted — the chat can only read this account.") +
                  "</div>"
                : "") +
            scopeBlock +
            error +
            '<div class="drive-card-actions">' + actions + "</div>" +
            "</div>"
        );
    }).join("");
    content.innerHTML =
        '<div class="empty-state" style="text-align:left">' +
        "<h3>External drives</h3>" +
        '<p>Connect OneDrive or Google Drive to browse their files alongside your Drive. Content is mirrored as metadata; downloads stream from the provider.</p>' +
        '<div class="drive-card-grid">' + cards + "</div>" +
        "</div>";
}

// Render the mirrored listing of one connected provider.
function renderExternalFiles(provider, payload) {
    var content = extContent();
    if (!content) return;
    var files = (payload && payload.files) || [];
    var header =
        '<div class="drive-toolbar-left">' +
        '<button class="breadcrumb-item" data-ext-action="back">External drives</button>' +
        '<span class="breadcrumb-separator">/</span>' +
        '<span class="breadcrumb-item">' + extEscape(provider.display_name || provider) + "</span>" +
        '<button class="btn-secondary-full" data-ext-action="sync" data-provider="' + extEscape(provider.provider || provider) + '">Sync now</button>' +
        "</div>";
    if (!files.length) {
        content.innerHTML = header + '<div class="empty-state"><h3>No files mirrored</h3><p>Run a sync to pull the account listing.</p></div>';
        return;
    }
    var rows = files.map(function (f) {
        return (
            '<div class="file-item" data-ext-file="' + extEscape(f.remote_id) + '">' +
            '<div class="file-name"><span class="file-icon" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("file", 16) : "") + '</span>' + extEscape(f.name) + "</div>" +
            '<div class="file-size">' + formatFileSize(f.size_bytes) + "</div>" +
            '<div class="file-date">' + (f.modified_at ? formatDate(f.modified_at) : "") + "</div>" +
            '<div class="file-actions"><button class="btn-icon" data-ext-action="download" data-provider="' +
            extEscape(f.provider) + '" data-remote-id="' + extEscape(f.remote_id) +
            '" title="Download from provider">' + (window.GBIcons ? window.GBIcons.html("download", 14) : "") + '</button></div>' +
            "</div>"
        );
    }).join("");
    content.innerHTML = header + '<div class="file-list" id="external-file-list">' + rows + "</div>";
}

async function loadExternalTab() {
    // #2925 — the Connected tab is a desktop-only surface: a cloud host has no
    // OAuth connector routes, so never request them even if a stale saved tab
    // or a programmatic tab switch reaches this loader.
    if (!isDesktopLocal()) return;
    var content = extContent();
    if (!content) return;
    if (externalProvider) {
        await browseExternalProvider(externalProvider);
        return;
    }
    content.innerHTML = '<div class="loading-state"><div class="spinner"></div><p data-i18n="drive-state-loading-external-drives"></p></div>';
    try {
        var payload = await extApiRequest("/connections");
        externalConnections = (payload && payload.providers) || [];
        renderExternalConnections();
    } catch (err) {
        content.innerHTML = '<div class="empty-state"><h3 data-i18n="drive-state-could-not-load-external-drives"></h3><p>' + extEscape(err.message) + "</p></div>";
    }
}

async function browseExternalProvider(providerId) {
    var content = extContent();
    if (content) content.innerHTML = '<div class="loading-state"><div class="spinner"></div><p data-i18n="drive-state-loading-files"></p></div>';
    var known = externalConnections.find(function (p) { return p.provider === providerId; }) || { provider: providerId };
    try {
        var payload = await extApiRequest("/files?provider=" + encodeURIComponent(providerId));
        renderExternalFiles(known, payload);
    } catch (err) {
        if (content) {
            content.innerHTML = '<div class="empty-state"><h3 data-i18n="drive-state-could-not-load-files"></h3><p>' + extEscape(err.message) + "</p></div>";
        }
    }
}

// #1643 — the consent screen renders the scopes the server will actually
// request (`requested_scopes` + `scope_descriptions` from /connections), so the
// copy cannot drift from the OAuth grant.
function showConnectorConsent(providerId) {
    var provider = externalConnections.find(function (p) { return p.provider === providerId; }) || {};
    var name = provider.display_name || providerId;
    var scopes = Array.isArray(provider.requested_scopes) ? provider.requested_scopes : [];
    var descriptions = Array.isArray(provider.scope_descriptions) ? provider.scope_descriptions : [];
    var modal = document.getElementById("consent-modal");
    if (modal) modal.remove();
    modal = document.createElement("div");
    modal.id = "consent-modal";
    modal.style.cssText = "position:fixed;top:0;left:0;width:100%;height:100%;background:color-mix(in srgb, var(--palette-0f172a) 85%, transparent);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);backdrop-filter:blur(8px);";
    var items = scopes.map(function (scope, index) {
        var detail = descriptions[index] ? '<div style="color:var(--palette-64748b);font-size: var(--id-text-xs);">' + extEscape(descriptions[index]) + '</div>' : "";
        return '<li style="padding:6px 0;color:var(--palette-cbd5e1);"><code style="font-size: var(--id-text-xs);">' + extEscape(scope) + '</code>' + detail + '</li>';
    }).join("");
    if (!items) {
        items = '<li style="padding:6px 0;color:var(--palette-f87171);">This provider is not configured on this deployment.</li>';
    }
    modal.innerHTML = '<div style="background:var(--palette-1e293b);border:1px solid #334155;border-radius: var(--id-radius-control);width:90%;max-width:480px;padding:24px;box-shadow:0 25px 50px -12px color-mix(in srgb, var(--palette-000000) 50%, transparent);">'
        + '<div style="display:flex;align-items:center;gap:12px;margin-bottom:16px;"><span aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("folder", 32) : "") + '</span><h3 style="margin:0;color:var(--palette-f8fafc);">Connect ' + extEscape(name) + '</h3></div>'
        + '<p style="color:var(--palette-94a3b8);font-size: var(--id-text-sm);margin-bottom:12px;">' + extEscape(name) + ' will grant this workspace:</p>'
        + '<ul style="list-style:none;padding:0;margin:0 0 16px;">' + items + '</ul>'
        + '<p style="color:var(--palette-94a3b8);font-size: var(--id-text-xs);margin-bottom:8px;">Mirrored metadata stays <strong>private</strong> to this workspace. Downloads stream from the provider; your account password is never stored.</p>'
        + '<p style="color:var(--palette-64748b);font-size: var(--id-text-xs);margin-bottom:20px;">You can disconnect at any time; revoking deletes the tokens and the mirrored listing.</p>'
        + '<div style="display:flex;gap:10px;justify-content:flex-end;">'
        + '<button onclick="document.getElementById(\'consent-modal\').remove()" style="background:#334155;border:none;border-radius: var(--id-radius-sm);color:var(--palette-f8fafc);padding:10px 20px;cursor:pointer;font-weight:500;">Cancel</button>'
        + '<button onclick="document.getElementById(\'consent-modal\').remove();DriveExternal.doConnect(\'' + extEscape(providerId) + '\')" style="background:var(--palette-3b82f6);border:none;border-radius: var(--id-radius-sm);color:var(--id-surface-solid);padding:10px 20px;cursor:pointer;font-weight:500;">Allow &amp; Connect</button>'
        + '</div></div>';
    modal.addEventListener("click", function (e) { if (e.target === modal) modal.remove(); });
    document.body.appendChild(modal);
}

async function connectExternalProvider(providerId) {
    showConnectorConsent(providerId);
}

async function doConnectProvider(providerId) {
    try {
        showNotification("Opening " + providerId + "...", "info");
        var payload = await extApiRequest("/connect", {
            method: "POST",
            body: JSON.stringify({ provider: providerId }),
        });
        if (!payload || !payload.authorize_url) throw new Error("no authorization URL returned");
        window.location.href = payload.authorize_url;
    } catch (err) {
        showNotification("Connect failed: " + err.message, "error");
    }
}

async function syncExternalProvider(providerId) {
    try {
        showNotification("Syncing " + providerId + "...", "info");
        var report = await extApiRequest("/sync", {
            method: "POST",
            body: JSON.stringify({ provider: providerId }),
        });
        if (report && report.error) {
            showNotification("Sync reported: " + report.error, "warning");
        } else {
            showNotification("Synced " + (report ? report.upserted : 0) + " file(s)", "success");
        }
        await loadExternalTab();
    } catch (err) {
        showNotification("Sync failed: " + err.message, "error");
    }
}

async function disconnectExternalProvider(providerId) {
    var known = externalConnections.find(function (p) { return p.provider === providerId; }) || {};
    var shared = Array.isArray(known.scopes) && known.scopes.length ? "\n\nAccess being revoked: " + known.scopes.join(", ") : "";
    var ok = await new Promise(function (resolve) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            try {
                window.GBModal.confirm(gbT("drive-str-disconnect", "Disconnect ") + providerId + "? The mirrored listing and tokens are deleted." + shared, "Confirm", function () { resolve(true); }, function () { resolve(false); });
                return;
            } catch (e) { /* fall through */ }
        }
        resolve(false);
    });
    if (!ok) return;
    try {
        await extApiRequest("/disconnect", {
            method: "POST",
            body: JSON.stringify({ provider: providerId }),
        });
        showNotification(providerId + " disconnected", "success");
        if (externalProvider === providerId) externalProvider = null;
        await loadExternalTab();
    } catch (err) {
        showNotification("Disconnect failed: " + err.message, "error");
    }
}

async function downloadExternalFile(providerId, remoteId) {
    try {
        const headers = {};
        const token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token");
        if (token) headers["Authorization"] = "Bearer " + token;
        const url = EXT_BASE + "/download/" + encodeURIComponent(providerId) + "/" + encodeURIComponent(remoteId);
        const response = await fetch(url, { headers: headers });
        if (!response.ok) throw new Error("HTTP " + response.status);
        const blob = await response.blob();
        const disposition = response.headers.get("Content-Disposition") || "";
        const match = /filename="([^"]+)"/.exec(disposition);
        const name = match ? match[1] : "download";
        const objectUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = objectUrl;
        a.download = name;
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        URL.revokeObjectURL(objectUrl);
        showNotification("Downloaded " + name, "success");
    } catch (err) {
        showNotification("Download failed: " + err.message, "error");
    }
}

// One delegated listener for every action in the tab: the listing is rebuilt on
// every render, so per-button wiring would have to be redone each time.
function bindExternalEvents() {
    document.addEventListener("click", function (event) {
        var trigger = event.target.closest("[data-ext-action]");
        if (!trigger) return;
        var action = trigger.dataset.extAction;
        var providerId = trigger.dataset.provider;
        if (action === "connect") connectExternalProvider(providerId);
        else if (action === "sync") syncExternalProvider(providerId);
        else if (action === "disconnect") disconnectExternalProvider(providerId);
        else if (action === "download") downloadExternalFile(providerId, trigger.dataset.remoteId);
        else if (action === "browse") {
            externalProvider = providerId;
            loadExternalTab();
        } else if (action === "back") {
            externalProvider = null;
            loadExternalTab();
        }
    });
}

// The OAuth callback redirects to /drive?external=...; land on the tab it
// refers to and clear the query so a reload does not replay it.
function handleExternalCallbackParams() {
    var params = new URLSearchParams(window.location.search);
    var outcome = params.get("external");
    if (!outcome) return;
    var provider = params.get("provider");
    var reason = params.get("reason");
    if (outcome === "connected") {
        showNotification((provider || "Account") + " connected", "success");
        externalProvider = null;
    } else if (outcome === "error") {
        showNotification("Connection failed: " + (reason || "unknown error"), "error");
    }
    params.delete("external");
    params.delete("provider");
    params.delete("reason");
    var rest = params.toString();
    window.history.replaceState({}, "", window.location.pathname + (rest ? "?" + rest : ""));
}

window.DriveExternal = {
    load: loadExternalTab,
    bind: bindExternalEvents,
    handleCallbackParams: handleExternalCallbackParams,
    doConnect: doConnectProvider,
};