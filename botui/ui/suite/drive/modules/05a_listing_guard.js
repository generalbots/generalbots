"use strict";

/*
 * #3729 — a listing response may only paint the pane while its request is
 * still the newest one for the same backend/bucket/path/scope. loadFiles
 * bumps the generation when it starts; a slow Root response that arrives
 * after My Files was opened is dropped instead of replacing the rows.
 */
function driveListingKey(state) {
    return [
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
        backend: currentBackend,
        bucket: getEffectiveBucket(),
        path: currentPath,
        scope: currentScope,
    }) === driveListingScopeKey;
}
