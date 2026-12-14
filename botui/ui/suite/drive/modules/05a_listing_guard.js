"use strict";

/*
 * #3729 — a listing response may only paint the pane while its request is
 * still the newest one for the same backend/bucket/path/scope. loadFiles
 * bumps the generation when it starts; a slow Root response that arrives
 * after My Files was opened is dropped instead of replacing the rows.
 */
function driveListingKey(state) {
    return [
        state && state.tab ? state.tab : "",
        state && state.backend ? state.backend : "",
        state && state.bucket ? state.bucket : "",
        state && state.path ? state.path : "",
        state && state.scope ? state.scope : "",
    ].join("\u0000");
}

function beginDriveListingRequest() {
    driveListingGeneration += 1;
    return driveListingGeneration;
}

function currentDriveListingTarget(generation, path, scope) {
    var target = {
        generation: generation,
        tab: currentTab,
        backend: currentBackend,
        bucket: getEffectiveBucket(),
        path: path === undefined ? currentPath : path,
        scope: scope === undefined ? currentScope : scope,
        localRoot: currentLocalRoot,
    };
    driveListingScopeKey = driveListingKey(target);
    return target;
}

function isDriveListingCurrent(target) {
    if (!target || target.generation !== driveListingGeneration) return false;
    return driveListingKey({
        tab: currentTab,
        backend: currentBackend,
        bucket: getEffectiveBucket(),
        path: currentPath,
        scope: currentScope,
    }) === driveListingScopeKey;
}

/*
 * #3766 — search owns the pane just like a listing. A result belongs to the
 * query, tab, backend/bucket/path/scope and listing generation that were live
 * when the search started. Any navigation bumps the listing generation, and a
 * new search (or a tab switch) bumps the search generation, so an older
 * success, empty result or failure is ignored instead of repainting the pane
 * or announcing a stale notification.
 */
let driveSearchGeneration = 0;
let driveSearchState = null;

function clearDriveSearchState() {
    driveSearchGeneration += 1;
    driveSearchState = null;
}

function beginDriveSearchRequest(query, allBuckets) {
    driveSearchGeneration += 1;
    driveSearchState = {
        query: String(query === undefined || query === null ? "" : query),
        allBuckets: allBuckets !== false,
        generation: driveSearchGeneration,
        listingGeneration: driveListingGeneration,
        mountGeneration: driveMountGeneration,
        tab: currentTab,
        backend: currentBackend,
        bucket: getEffectiveBucket(),
        path: currentPath,
        scope: currentScope,
    };
    return driveSearchState;
}

function isDriveSearchCurrent(request) {
    if (!request || request.generation !== driveSearchGeneration) return false;
    if (request.listingGeneration !== driveListingGeneration) return false;
    if (request.mountGeneration !== driveMountGeneration) return false;
    return driveListingKey({
        tab: currentTab,
        backend: currentBackend,
        bucket: getEffectiveBucket(),
        path: currentPath,
        scope: currentScope,
    }) === driveListingKey(request);
}

/*
 * #3730 — the Explorer requests one bounded page of immediate children.
 * `next_cursor` belongs to this exact folder; any navigation resets it so a
 * stale token can never be replayed against another location.
 */
const DRIVE_PAGE_LIMIT = 200;
var drivePageState = {
    path: "",
    bucket: "",
    backend: "",
    localRoot: "",
    scope: "",
    items: [],
    nextCursor: null,
    loading: false,
};

function resetDrivePageState() {
    drivePageState = {
        path: currentPath || "",
        bucket: getEffectiveBucket() || currentBucket || "",
        backend: currentBackend || "otterio",
        localRoot: currentLocalRoot || "",
        scope: currentScope || "user",
        items: [],
        nextCursor: null,
        loading: false,
    };
}

function driveListPageParams(options) {
    var params = new URLSearchParams();
    var opts = options || {};
    if (opts.backend === "local") {
        params.set("backend", "local");
        if (opts.localRoot) params.set("root", opts.localRoot);
        if (opts.path) params.set("path", opts.path);
    } else {
        if (opts.bucket) params.set("bucket", opts.bucket);
        if (opts.path) params.set("path", opts.path);
        params.set("scope", opts.scope || "user");
    }
    params.set("limit", String(opts.limit || DRIVE_PAGE_LIMIT));
    if (opts.continuation) params.set("continuation", opts.continuation);
    return params;
}

function drivePagePayload(payload) {
    if (Array.isArray(payload)) {
        return { items: payload, nextCursor: null };
    }
    return {
        items: payload && Array.isArray(payload.items) ? payload.items : [],
        nextCursor: payload && payload.next_cursor ? payload.next_cursor : null,
    };
}

async function loadMoreFiles() {
    if (!drivePageState.nextCursor || drivePageState.loading) return;
    var content = document.getElementById("drive-content") || document.getElementById("file-grid");
    if (!content) return;
    var request = {
        path: drivePageState.path,
        bucket: drivePageState.bucket,
        backend: drivePageState.backend,
        localRoot: drivePageState.localRoot,
        scope: drivePageState.scope,
        continuation: drivePageState.nextCursor,
        generation: driveListingGeneration,
    };
    drivePageState.loading = true;
    renderDrivePageActions(content, { hasMore: true, loading: true });
    try {
        var params = driveListPageParams(request);
        var payload = await apiRequest("/list?" + params.toString());
        if (request.generation !== driveListingGeneration ||
            request.path !== drivePageState.path ||
            request.bucket !== drivePageState.bucket) {
            return;
        }
        var page = drivePagePayload(payload);
        drivePageState.items = drivePageState.items.concat(page.items);
        drivePageState.nextCursor = page.nextCursor;
        drivePageState.loading = false;
        renderFiles(page.items, { append: true, hasMore: !!page.nextCursor });
    } catch (err) {
        if (request.generation !== driveListingGeneration) return;
        drivePageState.loading = false;
        renderDrivePageActions(content, { hasMore: true, error: true });
    }
}
