"use strict";

async function probeLayout(bucket, path) {
    try {
        const items = await apiRequest(
            "/list?bucket=" + encodeURIComponent(bucket) +
            "&path=" + encodeURIComponent(path) + "&scope=bot"
        );
        return (Array.isArray(items) && items.length > 0) ? "content" : "empty";
    } catch (err) {
        console.warn("Drive layout probe failed for " + bucket + "/" + path + ":", err);
        return "error";
    }
}

async function discoverBuckets() {
    try {
        if (window.__BOT_IS_PUBLIC__ && !currentBucket && !bucketLayoutResolved) {
            bucketLayoutResolved = true;
            var localBot = window.__INITIAL_BOT_NAME__ || "default";
            currentBucket = localBot + ".gbai";
            currentGborgBucket = null;
            currentGborgBranch = localBot;
            retryCount = 0;
            return;
        }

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
