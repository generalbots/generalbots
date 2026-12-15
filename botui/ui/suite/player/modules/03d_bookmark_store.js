"use strict";

function plBookmarkIdentity() {
    try {
        return window.GBSessionIsolation?.currentScope() || window.localStorage.getItem("gb-local-identity") || "";
    } catch (error) {
        return "";
    }
}

function plBookmarkStorage(context) {
    if (!context.identity || context.identity !== plBookmarkIdentity()) {
        throw new Error("Player bookmark identity unavailable");
    }
    return window.localStorage;
}

function plDecodeBookmark(raw, id) {
    if (!raw) return null;
    try {
        const data = JSON.parse(raw);
        if (!data || typeof data.label !== "string" || !data.label || data.label.length > 120 ||
            !Number.isFinite(data.start) || data.start < 0 || typeof data.revision !== "string") return null;
        return { id, label: data.label, start: data.start, revision: data.revision };
    } catch (error) {
        return null;
    }
}

function plReadBookmarks(context) {
    const storage = plBookmarkStorage(context);
    const markers = [];
    for (let index = 0; index < storage.length; index += 1) {
        const key = storage.key(index);
        if (!key?.startsWith(context.prefix)) continue;
        const bookmark = plDecodeBookmark(storage.getItem(key), key.slice(context.prefix.length));
        if (bookmark) markers.push(bookmark);
    }
    return markers.sort((a, b) => a.start - b.start || a.label.localeCompare(b.label) || a.id.localeCompare(b.id));
}

function plWriteBookmark(context, id, before, after) {
    const storage = plBookmarkStorage(context);
    const key = context.prefix + id;
    const existing = plDecodeBookmark(storage.getItem(key), id);
    if (JSON.stringify(existing) !== JSON.stringify(before)) return false;
    if (after) {
        const { label, start, revision } = after;
        storage.setItem(key, JSON.stringify({ label, start, revision }));
    } else {
        storage.removeItem(key);
    }
    return true;
}

function plParseBookmarkTime(value) {
    const text = value.trim().replace(",", ".");
    if (!/^\d+(?::[0-5]\d){0,2}(?:\.\d{1,3})?$/.test(text)) return NaN;
    const parts = text.split(":").map(Number);
    return parts.reduce((result, part) => result * 60 + part, 0);
}

function plBookmarkTimeInput(seconds) {
    const fractional = Math.floor((seconds % 1) * 1000);
    return plFormatTime(seconds) + (fractional ? "." + String(fractional).padStart(3, "0") : "");
}
