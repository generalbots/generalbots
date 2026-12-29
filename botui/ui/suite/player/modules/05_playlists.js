"use strict";

/* Playlists: picker, create/rename/delete and "add current media". */

function plPlaylistName(playlist) {
    return playlist && playlist.name ? playlist.name : plTr("player-playlist-untitled", "Untitled playlist");
}

function plRenderPicker() {
    const host = plElement("playlist-picker");
    if (!host) return;
    host.innerHTML = "";
    if (!PL.playlists.length) {
        const empty = document.createElement("p");
        empty.className = "empty-message";
        empty.textContent = plTr("player-playlist-empty", "No playlist created");
        host.appendChild(empty);
        return;
    }
    PL.playlists.forEach((playlist) => {
        const row = document.createElement("div");
        row.className = "playlist-row";
        if (PL.playlist && PL.playlist.id === playlist.id) row.classList.add("active");

        const open = document.createElement("button");
        open.type = "button";
        open.className = "playlist-row-name";
        open.style.border = "none";
        open.style.background = "transparent";
        open.style.color = "inherit";
        open.style.font = "inherit";
        open.style.textAlign = "left";
        open.style.cursor = "pointer";
        open.textContent = plPlaylistName(playlist);
        open.addEventListener("click", () => plOpenPlaylist(playlist.id));

        const count = document.createElement("span");
        count.className = "playlist-row-count";
        count.textContent = String(playlist.item_count == null ? 0 : playlist.item_count);

        const actions = document.createElement("div");
        actions.className = "playlist-actions";

        const play = document.createElement("button");
        play.type = "button";
        play.textContent = "▶";
        play.setAttribute("aria-label", plTr("player-playlist-play", "Play"));
        play.title = plTr("player-playlist-play", "Play");
        play.addEventListener("click", (event) => {
            event.stopPropagation();
            plPlayPlaylist(playlist.id);
        });

        const rename = document.createElement("button");
        rename.type = "button";
        rename.textContent = "✎";
        rename.setAttribute("aria-label", plTr("player-playlist-rename", "Rename"));
        rename.title = plTr("player-playlist-rename", "Rename");
        rename.addEventListener("click", (event) => {
            event.stopPropagation();
            plRenamePlaylist(playlist);
        });

        const remove = document.createElement("button");
        remove.type = "button";
        remove.textContent = "🗑";
        remove.setAttribute("aria-label", plTr("player-playlist-delete", "Delete playlist"));
        remove.title = plTr("player-playlist-delete", "Delete playlist");
        remove.addEventListener("click", (event) => {
            event.stopPropagation();
            plDeletePlaylist(playlist);
        });

        actions.appendChild(play);
        actions.appendChild(rename);
        actions.appendChild(remove);
        row.appendChild(open);
        row.appendChild(count);
        row.appendChild(actions);
        host.appendChild(row);
    });
}

async function plLoadPlaylists(owner) {
    owner = owner || PL.owner;
    if (!plOwnerCanRender(owner)) return;
    const host = owner.root && typeof owner.root.querySelector === "function"
        ? owner.root.querySelector("#playlist-picker")
        : plElement("playlist-picker");
    const signal = owner && owner.controller ? owner.controller.signal : undefined;
    if (host) {
        host.innerHTML = "";
        const loading = document.createElement("p");
        loading.className = "loading-placeholder";
        loading.textContent = plTr("label-loading", "Loading…");
        host.appendChild(loading);
    }
    try {
        const lists = await plArray("/api/player/playlists", signal ? { signal: signal } : undefined);
        if (!plOwnerCanRender(owner)) return;
        PL.playlists = Array.isArray(lists) ? lists : [];
        if (PL.playlist) {
            const current = PL.playlists.find((item) => item.id === PL.playlist.id);
            if (!current) PL.playlist = null;
        }
        plRenderPicker();
    } catch (error) {
        if (!plOwnerCanRender(owner) || (error && error.name === "AbortError")) return;
        if (host) {
            host.innerHTML = "";
            const failed = document.createElement("p");
            failed.className = "empty-message";
            failed.textContent = plTr("player-playlist-error", "Failed to load playlists");
            host.appendChild(failed);
        }
        plQueueBanner(
            plTr("player-playlist-error-detail", "Could not load playlists: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => plLoadPlaylists(owner),
        );
    }
}

async function plOpenPlaylist(playlistId, owner) {
    owner = owner || PL.owner;
    if (!plOwnerCanRender(owner)) return;
    const signal = owner && owner.controller ? owner.controller.signal : undefined;
    try {
        const detail = await plJson("/api/player/playlists/" + encodeURIComponent(playlistId), signal ? { signal: signal } : undefined);
        if (!plOwnerCanRender(owner)) return;
        PL.playlist = detail;
        PL.queue = Array.isArray(detail.items) ? detail.items.slice() : [];
        PL.queueIndex = PL.current
            ? PL.queue.findIndex((item) => (item.media_path || "") === PL.current.path)
            : -1;
        plRenderPicker();
        plRenderQueue();
        plQueueBanner("");
        return true;
    } catch (error) {
        if (!plOwnerCanRender(owner) || (error && error.name === "AbortError")) return;
        plQueueBanner(
            plTr("player-playlist-open-failed", "Could not open the playlist: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => plOpenPlaylist(playlistId, owner),
        );
    }
}

async function plPlayPlaylist(playlistId) {
    const owner = PL.owner;
    if (!plOwnerCanRender(owner)) return;
    if (!await plOpenPlaylist(playlistId, owner)) return;
    if (!plOwnerCanRender(owner) || !PL.playlist || PL.playlist.id !== playlistId) return;
    const items = Array.isArray(PL.playlist.items) ? PL.playlist.items : [];
    const index = items.findIndex((item) => plIsPlayable(item));
    if (index === -1) {
        plAnnounce(plTr("player-playlist-empty-items", "Empty playlist"));
        return;
    }
    PL.queue = items.slice();
    PL.queueIndex = index;
    return plQueuePlayAt(index);
}

async function plCreatePlaylist() {
    const name = await plPrompt(plTr("player-playlist-name-prompt", "Playlist name:"));
    if (!name || !name.trim()) return;
    try {
        const playlist = await plJson("/api/player/playlists", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ name: name.trim(), visibility: "private" }),
        });
        await plLoadPlaylists();
        if (playlist && playlist.id) await plOpenPlaylist(playlist.id);
        plQueueBanner("");
        plAnnounce(plTr("player-playlist-created", "Playlist created"));
    } catch (error) {
        plQueueBanner(
            plTr("player-playlist-create-failed", "Could not create the playlist: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
        );
    }
}

async function plRenamePlaylist(playlist) {
    if (!playlist) return;
    const name = await plPrompt(plTr("player-playlist-rename-prompt", "New playlist name:"), playlist.name);
    if (!name || !name.trim()) return;
    try {
        await plJson("/api/player/playlists/" + encodeURIComponent(playlist.id), {
            method: "PATCH",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ name: name.trim() }),
        });
        await plLoadPlaylists();
        if (PL.playlist && PL.playlist.id === playlist.id) await plOpenPlaylist(playlist.id);
        plAnnounce(plTr("player-playlist-renamed", "Playlist renamed"));
    } catch (error) {
        plQueueBanner(
            plTr("player-playlist-rename-failed", "Could not rename the playlist: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => plRenamePlaylist(playlist),
        );
    }
}

async function plDeletePlaylist(playlist) {
    if (!playlist) return;
    const confirmed = await plConfirm(plTr("player-playlist-delete-confirm", "Delete this playlist?"));
    if (!confirmed) return;
    try {
        await plJson("/api/player/playlists/" + encodeURIComponent(playlist.id), { method: "DELETE" });
        if (PL.playlist && PL.playlist.id === playlist.id) {
            PL.playlist = null;
            PL.queue = [];
            PL.queueIndex = -1;
            plRenderQueue();
        }
        await plLoadPlaylists();
        plQueueBanner("");
        plAnnounce(plTr("player-playlist-deleted", "Playlist deleted"));
    } catch (error) {
        plQueueBanner(
            plTr("player-playlist-delete-failed", "Could not delete the playlist: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => plDeletePlaylist(playlist),
        );
    }
}

async function plQueueAddCurrent() {
    if (!PL.current) {
        plAnnounce(plTr("player-load-first", "Pick a media file first."));
        return;
    }
    if (!PL.playlist) {
        if (!PL.playlists.length) {
            await plCreatePlaylist();
        } else {
            await plOpenPlaylist(PL.playlists[0].id);
        }
        if (!PL.playlist) return;
    }
    try {
        await plJson("/api/player/playlists/" + encodeURIComponent(PL.playlist.id) + "/items", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                media_path: PL.current.path,
                title: PL.current.name || plBaseName(PL.current.path),
            }),
        });
        await plOpenPlaylist(PL.playlist.id);
        await plLoadPlaylists();
        plAnnounce(plTr("player-playlist-item-added", "Added to playlist"));
    } catch (error) {
        plQueueBanner(
            plTr("player-add-failed", "Could not add to the playlist: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => plQueueAddCurrent(),
        );
    }
}

function plPrompt(message, defaultValue) {
    return new Promise((resolve) => {
        if (window.GBModal && typeof window.GBModal.prompt === "function") {
            window.GBModal.prompt(message, defaultValue || "", (value) => {
                resolve(value == null ? null : String(value));
            });
            return;
        }
        resolve(null);
    });
}

function plConfirm(message) {
    return new Promise((resolve) => {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(message, () => resolve(true), () => resolve(false));
            return;
        }
        resolve(false);
    });
}
