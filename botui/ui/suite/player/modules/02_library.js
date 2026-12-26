"use strict";

/* Drive library: bounded recursive listing, filters, search and the honest
   empty/permission/offline/error states. Nothing is invented when a listing
   fails — the region says why it is empty. */

async function plListDir(path, options) {
    const suffix = path ? "&path=" + encodeURIComponent(path) : "";
    const items = await plArray(
        "/api/files/list?scope=" + encodeURIComponent(PL_SCOPE) + suffix + "&_=" + Date.now(),
        options,
    );
    return Array.isArray(items) ? items : [];
}

async function plCollectMedia(owner) {
    const folders = [{ path: "", depth: 0 }];
    const seen = Object.create(null);
    const files = [];
    let cursor = 0;
    let visited = 0;
    const signal = owner && owner.controller ? owner.controller.signal : undefined;
    const options = signal ? { signal: signal } : undefined;
    if (!plOwnerCanRender(owner)) return [];

    async function worker() {
        while (cursor < folders.length && visited < PL_MAX_DIRS) {
            if (!plOwnerCanRender(owner)) return;
            const folder = folders[cursor];
            cursor += 1;
            visited += 1;
            let items;
            try {
                items = await plListDir(folder.path, options);
            } catch (error) {
                if (!plOwnerCanRender(owner)) return;
                if (folder.depth === 0) throw error;
                continue;
            }
            if (!plOwnerCanRender(owner)) return;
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
    if (!plOwnerCanRender(owner)) return [];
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

function plRowElement(entry, owner) {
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
        if (!plOwnerCanRender(owner || PL.owner)) return;
        plPlayEntry(entry, owner || PL.owner);
        plCloseDrawers();
    });
    return row;
}

function plRenderLibrary(owner) {
    owner = owner || PL.owner;
    // Search and filter can redraw only a successful listing for this owner.
    if (!plOwnerCanRender(owner) || !owner.libraryReady) return;
    const scope = owner && owner.root && typeof owner.root.querySelector === "function" ? owner.root : document;
    const list = scope.querySelector("#file-list");
    const counter = scope.querySelector("#library-count");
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

    rows.forEach((entry) => list.appendChild(plRowElement(entry, owner)));
}

async function plLoadLibrary(owner) {
    owner = owner || PL.owner;
    if (!plOwnerCanRender(owner) || PL.loadingLibrary) return;
    PL.loadingLibrary = true;
    owner.libraryReady = false;
    const request = PL.libraryRequest + 1;
    PL.libraryRequest = request;
    const scope = owner.root && typeof owner.root.querySelector === "function" ? owner.root : document;
    const list = scope.querySelector("#file-list");
    const counter = scope.querySelector("#library-count");
    if (counter) counter.textContent = "";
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
        const media = await plCollectMedia(owner);
        if (!plOwnerCanRender(owner) || request !== PL.libraryRequest) return;
        PL.media = media;
        owner.libraryReady = true;
        plRenderLibrary(owner);
    } catch (error) {
        if (!plOwnerCanRender(owner) || request !== PL.libraryRequest || (error && error.name === "AbortError")) return;
        owner.libraryReady = false;
        plRenderLibraryError(error, owner);
    } finally {
        if (request === PL.libraryRequest) PL.loadingLibrary = false;
    }
}

function plRenderLibraryError(error, owner) {
    owner = owner || PL.owner;
    const list = owner && owner.root && typeof owner.root.querySelector === "function"
        ? owner.root.querySelector("#file-list")
        : document.getElementById("file-list");
    if (!list) return;
    list.innerHTML = "";
    list.setAttribute("aria-busy", "false");
    const retry = {
        label: plTr("player-retry", "Retry"),
        run: () => plLoadLibrary(owner),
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

async function plLoadRecent(owner) {
    owner = owner || PL.owner;
    if (!plOwnerCanRender(owner)) return;
    const host = owner.root && typeof owner.root.querySelector === "function"
        ? owner.root.querySelector("#recent-files")
        : document.getElementById("recent-files");
    if (!host) return;
    const request = PL.recentRequest + 1;
    PL.recentRequest = request;
    host.innerHTML = "";
    host.setAttribute("aria-busy", "true");
    const signal = owner && owner.controller ? owner.controller.signal : undefined;
    try {
        if (plOffline()) throw Object.assign(new Error("offline"), { code: "offline" });
        const items = await plArray("/api/files/recent?scope=" + encodeURIComponent(PL_SCOPE), signal ? { signal: signal } : undefined);
        if (!plOwnerCanRender(owner) || request !== PL.recentRequest) return;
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
        host.setAttribute("aria-busy", "false");
        if (!recent.length) {
            host.appendChild(plStateNode(plTr("player-recent-empty", "No recent media yet.")));
            return;
        }
        recent.forEach((entry) => host.appendChild(plRowElement(entry, owner)));
    } catch (error) {
        if (!plOwnerCanRender(owner) || request !== PL.recentRequest || (error && error.name === "AbortError")) return;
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
