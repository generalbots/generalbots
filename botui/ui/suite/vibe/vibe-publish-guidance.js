/*
 * #4517 — Vibe website publish budgets and actionable offload guidance.
 *
 * Mirrors botserver/crates/botvibe/src/publish/budget.rs so the user sees
 * the same limits the server enforces before a deploy is attempted:
 *   - static website: 256 MiB total, 4,000 files, 25 MiB per file
 *   - source/app publish: 20 MiB total, 2,000 files
 * The script has no dependencies and is loaded before New Project, Deploy
 * and the deploy confirmation so all three surfaces show the same text.
 */
(function () {
    "use strict";

    var STATIC_SITE_MAX_BYTES = 256 * 1024 * 1024;
    var STATIC_SITE_MAX_FILES = 4000;
    var STATIC_SITE_MAX_SINGLE_FILE_BYTES = 25 * 1024 * 1024;
    var PUBLISH_MAX_BYTES = 20 * 1024 * 1024;
    var PUBLISH_MAX_FILES = 2000;

    var LIMITS = {
        staticSiteMaxBytes: STATIC_SITE_MAX_BYTES,
        staticSiteMaxFiles: STATIC_SITE_MAX_FILES,
        staticSiteMaxSingleFileBytes: STATIC_SITE_MAX_SINGLE_FILE_BYTES,
        sourceMaxBytes: PUBLISH_MAX_BYTES,
        sourceMaxFiles: PUBLISH_MAX_FILES
    };

    function staticSiteLimitsText() {
        return "Static website publish limits: 256 MiB total, 4,000 files, " +
            "25 MiB per file (the generalbots.org websites fit these limits).";
    }

    function sourceLimitsText() {
        return "Source/app publish limit: 20 MiB total and 2,000 files. " +
            "Static websites use their own 256 MiB / 4,000 files / 25 MiB per-file budget.";
    }

    function offloadText() {
        return "If a site exceeds a limit, trim the largest files/directories, " +
            "set Publish directory to the static root (for example site), or " +
            "offload large media to object storage/CDN, reference its URL in the " +
            "site, and remove it from the published directory (git-backed repos " +
            "can also mark large assets export-ignore in .gitattributes). Only " +
            "files under Publish directory are published; rejection errors list " +
            "actual bytes/files and the largest directories and files.";
    }

    function summary(kind) {
        var normalized = String(kind || "").toLowerCase();
        if (!normalized) {
            return staticSiteLimitsText() + " " + sourceLimitsText() + " " + offloadText();
        }
        if (normalized === "website") {
            return staticSiteLimitsText() + " " + offloadText();
        }
        return sourceLimitsText() + " " + offloadText();
    }

    window.VibePublishGuidance = {
        LIMITS: LIMITS,
        staticSiteLimitsText: staticSiteLimitsText,
        sourceLimitsText: sourceLimitsText,
        offloadText: offloadText,
        summary: summary
    };
})();
