"use strict";

/*
 * #3728 — the layout probe already returns the first Root page. Keep that
 * page until the navigation that asked for it lists the same bucket, path and
 * scope, then hand it to loadFiles once instead of issuing the same /list
 * request a second time. A different location discards it.
 */
const DRIVE_PROBE_TTL_MS = 30000;
let driveProbeListing = null;
let driveNavigationId = 0;

/*
 * #3760 — a reopened window starts a new discovery wave. Drop the cached
 * layout probe and let discoverBuckets resolve the bucket again instead of
 * keeping the removed window's answer or an unfinished probe.
 */
function resetDriveDiscovery() {
    driveNavigationId += 1;
    driveProbeListing = null;
    bucketLayoutResolved = false;
}

async function probeLayout(bucket, path, scope) {
    var probeScope = scope || "bot";
    var navigationId = ++driveNavigationId;
    driveProbeListing = null;
    try {
        const params = driveListPageParams({
            backend: "otterio",
            bucket: bucket,
            path: path,
            scope: probeScope,
        });
        const payload = await apiRequest("/list?" + params.toString());
        var page = drivePagePayload(payload);
        driveProbeListing = {
            navigationId: navigationId,
            bucket: bucket,
            path: path,
            scope: probeScope,
            files: page.items,
            nextCursor: page.nextCursor,
            at: Date.now(),
        };
        return page.items.length > 0 ? "content" : "empty";
    } catch (err) {
        console.warn("Drive layout probe failed for " + bucket + "/" + path + ":", err);
        return "error";
    }
}

function takeDriveProbeListing(bucket, path, scope) {
    var probe = driveProbeListing;
    driveProbeListing = null;
    if (!probe) return null;
    if (probe.navigationId !== driveNavigationId) return null;
    if (probe.bucket !== bucket || probe.path !== path || probe.scope !== scope) return null;
    if (Date.now() - probe.at > DRIVE_PROBE_TTL_MS) return null;
    return { items: probe.files, nextCursor: probe.nextCursor || null };
}

async function discoverBuckets() {
    try {
        if (userInfo && userInfo.bucket) {
            var bucketName = userInfo.bucket;
            currentBucket = bucketName;
            if (bucketName.indexOf(".gborg") > 0) {
                currentGborgBucket = bucketName;
                currentGborgBranch = bucketName.replace(".gborg", "");
            } else {
                currentGborgBucket = null;
                currentGborgBranch = null;
            }
            retryCount = 0;
            return;
        }

        var botName = window.__INITIAL_BOT_NAME__ || window.location.pathname.split('/').filter(Boolean)[0] || '';
        if (botName) {
            currentGborgBranch = botName;
            if (bucketLayoutResolved) return;
            bucketLayoutResolved = true;
            var orgBucket = botName + ".gborg";
            var ownBucket = botName + ".gbai";
            if (await probeLayout(orgBucket, botName + ".gbai/" + botName + ".gbdrive") === "error") {
                currentBucket = ownBucket;
                currentGborgBucket = null;
            } else {
                currentBucket = orgBucket;
                currentGborgBucket = orgBucket;
            }
            return;
        }

        try {
            var url = botName ? '/buckets?bot=' + encodeURIComponent(botName) : '/buckets';
            const buckets = await apiRequest(url);
            availableBuckets = buckets || [];
            retryCount = 0;

            var gborg = availableBuckets.find(function(b) { return b.is_gborg; });
            var gbai = availableBuckets.find(function(b) { return b.is_gbai; });

            if (gborg) {
                currentGborgBucket = gborg.name;
                currentGborgBranch = gborg.name.replace(".gborg", "");
                currentBucket = gborg.name;
            } else if (gbai) {
                currentGborgBucket = null;
                currentGborgBranch = null;
                currentBucket = gbai.name;
            } else if (availableBuckets.length > 0) {
                currentGborgBucket = null;
                currentGborgBranch = null;
                currentBucket = availableBuckets[0].name;
            }
        } catch (apiErr) {
            console.warn("Failed to list buckets via API (admin only):", apiErr);
            if (!currentBucket) {
                var sessionBot = window.__INITIAL_BOT_NAME__ || 'default';
                currentBucket = sessionBot + '.gbai';
                currentGborgBucket = null;
                currentGborgBranch = sessionBot;
            }
        }

    } catch (err) {
        console.error("Failed to discover buckets:", err);
        const content = document.getElementById("drive-content") || document.getElementById("file-grid");
        if (content) {
            var canRetry = retryCount < MAX_RETRIES;
            var retryMsg = canRetry
                ? '<button class="btn-primary" onclick="DriveModule.retryWithBackoff()">Retry</button>'
                : '<p class="text-muted">Max retries reached. Please refresh the page.</p>';
            content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><circle cx="12" cy="12" r="10"></circle><line x1="12" y1="8" x2="12" y2="12"></line><line x1="12" y1="16" x2="12.01" y2="16"></line></svg><h3 data-i18n="drive-state-drive-connection-error"></h3><p>' + escapeHtml(err.message) + '</p>' + retryMsg + '</div>';
        }
    }
}
