"use strict";

/* Drive library: bounded recursive listing, filters, search and the honest
   empty/permission/offline/error states. Nothing is invented when a listing
   fails — the region says why it is empty. */

async function plListDir(path) {
    const suffix = path ? "&path=" + encodeURIComponent(path) : "";
    const items = await plArray(
        "/api/files/list?scope=" + encodeURIComponent(PL_SCOPE) + suffix + "&_=" + Date.now(),
    );
    return Array.isArray(items) ? items : [];
}

async function plCollectMedia() {
    const folders = [{ path: "", depth: 0 }];
    const seen = Object.create(null);
    const files = [];
    let cursor = 0;
    let visited = 0;

    async function worker() {
        while (cursor < folders.length && visited < PL_MAX_DIRS) {
            const folder = folders[cursor];
            cursor += 1;
            visited += 1;
            let items;
            try {
                items = await plListDir(folder.path);
            } catch (error) {
                if (folder.depth === 0) throw error;
                continue;
            }
            for (let i = 0; i < items.length; i += 1) {
                const item = items[i] || {};
                const path = String(item.path || "");
                if (!path) continue;
                if (item.is_dir) {
                    if (folder.depth + 1 <= PL_MAX_DEPTH && !seen[path]) {
                        seen[path] = true;
                        folders.push({ path: path, depth: folder.depth + 1 });
                    }
                    continue;
                }
                if (seen[path]) continue;
                const name = String(item.name || plBaseName(path));
                const kind = plKindFor(name);
                if (!kind) continue;
                seen[path] = true;
                files.push({
                    name: name,
                    path: path,
                    kind: kind,
                    size: Number(item.size) || 0,
                    modified: item.modified || null,
                });
            }
        }
    }

    await Promise.all([worker(), worker(), worker(), worker()]);
    files.sort((a, b) => a.name.localeCompare(b.name));
    return files;
}

function plLibraryMatches(entry) {
    if (PL.filter !== "all" && entry.kind !== PL.filter) return false;
    if (!PL.query) return true;
    return entry.name.toLowerCase().indexOf(PL.query) !== -1;
}

function plStateNode(message, tone, action) {
    const wrapper = document.createElement("div");
    wrapper.className = "file-list-state";
    wrapper.setAttribute("role", tone === "error" ? "alert" : "status");
    wrapper.setAttribute("aria-live", tone === "error" ? "assertive" : "polite");
    if (tone) wrapper.setAttribute("data-tone", tone);
    const text = document.createElement("p");
    text.className = "empty-message";
    text.textContent = message;
    wrapper.appendChild(text);
    if (action && action.label) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "btn-secondary btn-sm";
        button.textContent = action.label;
        button.addEventListener("click", action.run);
        wrapper.appendChild(button);
    }
    return wrapper;
}

function plRowElement(entry) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "file-row";
    row.setAttribute("data-path", entry.path);
    row.setAttribute("data-kind", entry.kind);
    row.title = entry.name;
    if (PL.current && PL.current.path === entry.path) {
        row.setAttribute("aria-current", "true");
    }

    const icon = document.createElement("span");
    icon.className = "file-row-icon";
    icon.setAttribute("aria-hidden", "true");
    icon.innerHTML = plKindIcon(entry.kind);

    const name = document.createElement("span");
    name.className = "file-row-name";
    name.textContent = entry.name;

    const meta = document.createElement("span");
    meta.className = "file-row-meta";
    meta.textContent = plFormatBytes(entry.size);

    row.appendChild(icon);
    row.appendChild(name);
    row.appendChild(meta);
    row.addEventListener("click", () => {
        plPlayEntry(entry);
        plCloseDrawers();
    });
    return row;
}

function plRenderLibrary() {
    const list = document.getElementById("file-list");
    const counter = document.getElementById("library-count");
    if (!list) return;
    const rows = PL.media.filter(plLibraryMatches);
    list.innerHTML = "";
    list.setAttribute("aria-busy", "false");

    if (counter) {
        counter.textContent = plTr("player-file-count", "{count} files", { count: rows.length });
    }

    if (!PL.media.length) {
        list.appendChild(
            plStateNode(
                plTr("player-empty-library", "No media in your Drive yet.") +
                    " " +
                    plTr("player-empty-library-hint", "Upload audio, video, images or documents from Drive and they appear here."),
            ),
        );
        return;
    }

    if (!rows.length) {
        const label =
            PL.query && PL.filter !== "all"
                ? plTr("player-empty-filter-query", 'No {kind} files match "{query}".', {
                      kind: PL.filter,
                      query: PL.query,
                  })
                : PL.query
                  ? plTr("player-empty-query", 'No files match "{query}".', { query: PL.query })
                  : plTr("player-empty-filter", "No files match this filter.");
        list.appendChild(plStateNode(label));
        return;
    }

    rows.forEach((entry) => list.appendChild(plRowElement(entry)));
}

async function plLoadLibrary() {
    if (PL.loadingLibrary) return;
    PL.loadingLibrary = true;
    const request = PL.libraryRequest + 1;
    PL.libraryRequest = request;
    const list = document.getElementById("file-list");
    if (list) {
        list.innerHTML = "";
        list.setAttribute("aria-busy", "true");
        const loading = document.createElement("div");
        loading.className = "loading-placeholder";
        loading.setAttribute("role", "status");
        loading.textContent = plTr("player-loading-library", "Loading media…");
        list.appendChild(loading);
    }

    try {
        if (plOffline()) {
            throw Object.assign(new Error("offline"), { code: "offline" });
        }
        const media = await plCollectMedia();
        if (request !== PL.libraryRequest) return;
        PL.media = media;
        plRenderLibrary();
    } catch (error) {
        if (request !== PL.libraryRequest) return;
        plRenderLibraryError(error);
    } finally {
        if (request === PL.libraryRequest) PL.loadingLibrary = false;
    }
}

function plRenderLibraryError(error) {
    const list = document.getElementById("file-list");
    if (!list) return;
    list.innerHTML = "";
    list.setAttribute("aria-busy", "false");
    const retry = {
        label: plTr("player-retry", "Retry"),
        run: () => plLoadLibrary(),
    };
    let message;
    if ((error && error.code === "offline") || plOffline()) {
        message = plTr("player-offline", "You are offline. Reconnect to browse your media.");
        list.appendChild(plStateNode(message, "error", retry));
        plAnnounce(message, "error");
        return;
    }
    if (plIsNetworkError(error)) {
        message = plTr("player-offline", "You are offline. Reconnect to browse your media.");
        list.appendChild(plStateNode(message, "error", retry));
        plAnnounce(message, "error");
        return;
    }
    const status = error && error.status;
    if (status === 401) {
        message = plTr("player-sign-in-drive-media", "Sign in to view your Drive media.");
    } else if (status === 403) {
        message = plTr("player-forbidden", "You do not have permission to open this media.");
    } else {
        message =
            plTr("player-load-drive-media-error", "Could not load your Drive media.") +
            (error && error.message ? " (" + error.message + ")" : "");
    }
    list.appendChild(plStateNode(message, "error", retry));
    plAnnounce(message, "error");
}

async function plLoadRecent() {
    const host = document.getElementById("recent-files");
    if (!host) return;
    host.innerHTML = "";
    host.setAttribute("aria-busy", "true");
    try {
        if (plOffline()) throw Object.assign(new Error("offline"), { code: "offline" });
        const items = await plArray("/api/files/recent?scope=" + encodeURIComponent(PL_SCOPE));
        const seen = Object.create(null);
        const recent = [];
        for (let i = 0; i < items.length && recent.length < PL_RECENT_LIMIT; i += 1) {
            const item = items[i] || {};
            const path = String(item.path || "");
            if (!path || item.is_dir || seen[path]) continue;
            const name = String(item.name || plBaseName(path));
            const kind = plKindFor(name);
            if (!kind) continue;
            seen[path] = true;
            recent.push({ name: name, path: path, kind: kind, size: Number(item.size) || 0 });
        }
        PL.recent = recent;
        host.setAttribute("aria-busy", "false");
        if (!recent.length) {
            host.appendChild(plStateNode(plTr("player-recent-empty", "No recent media yet.")));
            return;
        }
        recent.forEach((entry) => host.appendChild(plRowElement(entry)));
    } catch (error) {
        host.setAttribute("aria-busy", "false");
        const message =
            error && error.status === 401
                ? plTr("player-sign-in-recent-media", "Sign in to view recent media.")
                : plTr("player-load-recent-media-error", "Could not load recent media.");
        host.appendChild(plStateNode(message));
    }
}

function plSetFilter(kind) {
    PL.filter = kind || "all";
    document.querySelectorAll(".filter-btn").forEach((button) => {
        const active = button.getAttribute("data-type") === PL.filter;
        button.classList.toggle("active", active);
        button.setAttribute("aria-pressed", active ? "true" : "false");
    });
    plRenderLibrary();
}

function plSetQuery(value) {
    PL.query = String(value || "").trim().toLowerCase();
    const clear = document.getElementById("playerSearchClear");
    if (clear) clear.hidden = !PL.query;
    plRenderLibrary();
}
