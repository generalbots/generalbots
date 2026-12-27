"use strict";

/* Queue persistence: every reorder/remove is written to the server, rolled
   back when the write is refused and offered again as a retry. */

function plQueueBanner(message, retry) {
    const banner = plElement("queue-banner");
    if (!banner) return;
    banner.innerHTML = "";
    if (!message) {
        banner.hidden = true;
        return;
    }
    const text = document.createElement("span");
    text.textContent = message;
    banner.appendChild(text);
    if (typeof retry === "function") {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = plTr("player-retry", "Retry");
        button.addEventListener("click", () => {
            banner.hidden = true;
            retry();
        });
        banner.appendChild(button);
    }
    banner.hidden = false;
}

function plRenderQueue() {
    const host = plElement("playlist-items");
    if (!host) return;
    host.innerHTML = "";
    plRenderNowPlaying();
    const items = PL.playlist && Array.isArray(PL.playlist.items) ? PL.playlist.items : [];
    if (!items.length) {
        const empty = document.createElement("p");
        empty.className = "empty-message";
        empty.textContent = plTr("player-queue-empty", "Nothing queued");
        host.appendChild(empty);
        return;
    }
    const currentPath = PL.current ? PL.current.path : "";
    let currentIndex = items.findIndex((item) => (item.media_path || "") === currentPath);
    let nextIndex = -1;
    const from = currentIndex === -1 ? 0 : currentIndex + 1;
    for (let i = from; i < items.length; i += 1) {
        if (plIsPlayable(items[i])) {
            nextIndex = i;
            break;
        }
    }
    items.forEach((item, index) => {
        const path = item.media_path || "";
        const label = item.title || plBaseName(path);
        const row = document.createElement("div");
        row.className = "playlist-item";
        if (index === nextIndex) row.classList.add("up-next");
        row.setAttribute("data-id", item.id);
        row.setAttribute("data-path", path);
        row.setAttribute("draggable", "true");
        if (PL.current && PL.current.path === path) row.classList.add("playing");

        const order = document.createElement("span");
        order.className = "playlist-item-index";
        order.textContent = String(index + 1);

        const title = document.createElement("button");
        title.type = "button";
        title.className = "playlist-item-title";
        title.textContent = label;
        title.addEventListener("click", () => plPlayQueueIndex(index));

        if (index === nextIndex) {
            const badge = document.createElement("span");
            badge.className = "queue-next-badge";
            badge.textContent = plTr("player-up-next-label", "Up next");
            row.appendChild(order);
            row.appendChild(title);
            const playable = document.createElement("span");
            playable.className = "queue-next-state";
            playable.textContent = plTr("player-playable", "Playable");
            row.appendChild(badge);
            row.appendChild(playable);
        } else {
            row.appendChild(order);
            row.appendChild(title);
        }

        const up = document.createElement("button");
        up.type = "button";
        up.className = "queue-item-btn";
        up.textContent = "↑";
        up.disabled = index === 0;
        up.title = plTr("player-move-up", "Move up");
        up.setAttribute("aria-label", plTr("player-move-up", "Move up") + ": " + label);
        up.addEventListener("click", () => plQueueMoveTo(item.id, index - 1));

        const down = document.createElement("button");
        down.type = "button";
        down.className = "queue-item-btn";
        down.textContent = "↓";
        down.disabled = index === items.length - 1;
        down.title = plTr("player-move-down", "Move down");
        down.setAttribute("aria-label", plTr("player-move-down", "Move down") + ": " + label);
        down.addEventListener("click", () => plQueueMoveTo(item.id, index + 1));

        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "queue-item-btn remove";
        remove.textContent = "✕";
        remove.title = plTr("player-playlist-remove", "Remove");
        remove.setAttribute("aria-label", plTr("player-playlist-remove", "Remove") + ": " + label);
        remove.addEventListener("click", () => plQueueRemove(item.id));

        row.addEventListener("dragstart", (event) => {
            row.classList.add("dragging");
            event.dataTransfer.setData("text/plain", item.id);
            event.dataTransfer.effectAllowed = "move";
        });
        row.addEventListener("dragend", () => row.classList.remove("dragging"));
        row.addEventListener("dragover", (event) => {
            event.preventDefault();
            event.dataTransfer.dropEffect = "move";
        });
        row.addEventListener("drop", (event) => {
            event.preventDefault();
            const dragged = event.dataTransfer.getData("text/plain");
            if (!dragged || dragged === item.id) return;
            plQueueMoveBefore(dragged, item.id);
        });

        row.appendChild(up);
        row.appendChild(down);
        row.appendChild(remove);
        host.appendChild(row);
    });
}

function plRenderNowPlaying() {
    const node = plElement("queue-now-playing");
    if (!node) return;
    if (!PL.current) {
        node.hidden = true;
        node.textContent = "";
        return;
    }
    node.hidden = false;
    const key = PL.current.kind === "document" ? "player-queue-viewing" : "player-queue-now-playing";
    const fallback = PL.current.kind === "document" ? "Viewing: {name}" : "Now playing: {name}";
    node.textContent = plTr(key, fallback, { name: PL.current.name });
}

function plQueueSnapshot() {
    return PL.playlist && Array.isArray(PL.playlist.items) ? PL.playlist.items.slice() : [];
}

function plApplyOrder(ids) {
    if (!PL.playlist || !Array.isArray(PL.playlist.items)) return;
    const byId = Object.create(null);
    PL.playlist.items.forEach((item) => {
        byId[item.id] = item;
    });
    const ordered = ids.map((id) => byId[id]).filter(Boolean);
    if (ordered.length !== PL.playlist.items.length) return;
    PL.playlist.items = ordered;
    plRenderQueue();
}

async function plPersistOrder(previous, desiredIds) {
    try {
        await plJson("/api/player/playlists/" + encodeURIComponent(PL.playlist.id) + "/reorder", {
            method: "PUT",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ item_ids: desiredIds }),
        });
        plQueueBanner("");
    } catch (error) {
        PL.playlist.items = previous;
        plRenderQueue();
        plQueueBanner(
            plTr("player-reorder-failed", "Could not save the new order: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => {
                plApplyOrder(desiredIds);
                plPersistOrder(previous, desiredIds);
            },
        );
    }
}

function plQueueMoveTo(itemId, index) {
    if (!PL.playlist || !Array.isArray(PL.playlist.items)) return;
    const items = PL.playlist.items.slice();
    const from = items.findIndex((item) => item.id === itemId);
    if (from === -1) return;
    const target = Math.max(0, Math.min(items.length - 1, index));
    if (from === target) return;
    const previous = plQueueSnapshot();
    const moved = items.splice(from, 1)[0];
    items.splice(target, 0, moved);
    PL.playlist.items = items;
    plRenderQueue();
    plPersistOrder(previous, items.map((item) => item.id));
}

function plQueueMoveBefore(draggedId, targetId) {
    if (!PL.playlist || !Array.isArray(PL.playlist.items)) return;
    const items = PL.playlist.items.slice();
    const from = items.findIndex((item) => item.id === draggedId);
    const to = items.findIndex((item) => item.id === targetId);
    if (from === -1 || to === -1 || from === to) return;
    const previous = plQueueSnapshot();
    const moved = items.splice(from, 1)[0];
    const insertAt = from < to ? to - 1 : to;
    items.splice(insertAt, 0, moved);
    PL.playlist.items = items;
    plRenderQueue();
    plPersistOrder(previous, items.map((item) => item.id));
}

async function plQueueRemove(itemId) {
    if (!PL.playlist || !Array.isArray(PL.playlist.items)) return;
    const previous = plQueueSnapshot();
    PL.playlist.items = previous.filter((item) => item.id !== itemId);
    plRenderQueue();
    try {
        await plJson(
            "/api/player/playlists/" + encodeURIComponent(PL.playlist.id) + "/items/" + encodeURIComponent(itemId),
            { method: "DELETE" },
        );
        await plLoadPlaylists();
        plQueueBanner("");
    } catch (error) {
        PL.playlist.items = previous;
        plRenderQueue();
        plQueueBanner(
            plTr("player-remove-failed", "Could not remove the item: {error}", {
                error: error && error.message ? error.message : String(error),
            }),
            () => plQueueRemove(itemId),
        );
    }
}

async function plQueuePlayAt(index) {
    const item = PL.queue[index];
    if (!item) return;
    const owner = PL.owner;
    if (!plOwnerCanRender(owner)) return;
    PL.queueIndex = index;
    const path = item.media_path || item.path || "";
    const name = item.title || item.name || plBaseName(path);
    const loaded = await plPlayEntry({
        path: path,
        name: name,
        kind: item.kind || plKindFor(name) || "audio",
        size: item.size || 0,
    }, owner);
    if (loaded && item.media_path) plRecordPlayback(item);
}

function plPlayQueueIndex(index) {
    if (!PL.playlist || !Array.isArray(PL.playlist.items)) {
        plQueuePlayAt(index);
        return;
    }
    if (!PL.playlist.items[index]) return;
    PL.queue = PL.playlist.items.slice();
    plQueuePlayAt(index);
}

function plQueueStep(delta, automatic) {
    if (!PL.queue.length) {
        if (!automatic) plAnnounce(plTr("player-queue-empty", "Nothing queued"));
        return;
    }
    const next = PL.queueIndex + delta;
    if (next < 0) {
        plQueuePlayAt(0);
        return;
    }
    if (next >= PL.queue.length) {
        if (!automatic) plAnnounce(plTr("player-queue-end", "End of the queue."));
        return;
    }
    plQueuePlayAt(next);
}

function plRecordPlayback(item) {
    if (!item || !item.media_path) return;
    plJson("/api/player/playbacks", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
            item_id: item.id || null,
            media_path: item.media_path,
            event_type: "play",
            position_seconds: 0,
        }),
    }).catch(() => {
        /* analytics must never block playback */
    });
}
