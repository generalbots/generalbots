"use strict";

let driveDiscovery = null;

function resetDriveDiscovery() {
    driveDiscovery = null;
}

function discoverBuckets(navigationId) {
    if (currentBucket) return Promise.resolve(null);
    if (driveDiscovery) return driveDiscovery.then(function () { return null; });

    const pending = resolveDriveBucket(navigationId, driveMountGeneration);
    driveDiscovery = pending;
    return pending.finally(function () {
        if (driveDiscovery === pending) driveDiscovery = null;
    });
}

async function resolveDriveBucket(navigationId, mountGeneration) {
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

        var pathSegment = window.location.pathname.split('/').filter(Boolean)[0] || '';
        if (pathSegment === 'suite') pathSegment = '';
        var botName = window.__INITIAL_BOT_NAME__ || pathSegment;
        if (botName) {
            const orgBucket = botName + ".gborg";
            const path = botName + ".gbai/" + botName + ".gbdrive";
            const scope = "bot";
            const params = driveListPageParams({ bucket: orgBucket, path: path, scope: scope });
            let page;
            try {
                page = readDriveListingPage(await apiRequest("/list?" + params.toString()));
            } catch (err) {
                console.warn("Drive organization bucket probe failed:", err);
                const legacyLayout = err.status === 403 || err.status === 404 ||
                    /nosuchbucket|no such bucket|bucket does not exist/i.test(err.message);
                if (navigationId !== undefined && !legacyLayout) return { failed: true };
            }
            if (mountGeneration !== driveMountGeneration || currentBucket) return null;
            currentGborgBranch = botName;
            currentGborgBucket = page ? orgBucket : null;
            currentBucket = currentGborgBucket || botName + ".gbai";
            return page ? { navigationId, bucket: orgBucket, path, scope, page } : null;
        }

        try {
            const buckets = await apiRequest("/buckets");
            if (mountGeneration !== driveMountGeneration) return null;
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
            if (mountGeneration !== driveMountGeneration) return null;
            console.warn("Failed to list buckets via API (admin only):", apiErr);
            if (!currentBucket) {
                var sessionBot = window.__INITIAL_BOT_NAME__ || 'default';
                currentBucket = sessionBot + '.gbai';
                currentGborgBucket = null;
                currentGborgBranch = sessionBot;
            }
        }

    } catch (err) {
        if (mountGeneration !== driveMountGeneration) return null;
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
