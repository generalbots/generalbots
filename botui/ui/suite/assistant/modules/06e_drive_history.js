"use strict";
/* Version history and share link for the assistant inline Drive view (#3291).

   The dialog exists once, in /suite/drive/modules/97_file_actions.js
   (window.GBDriveFileActions). This module keeps the two globals the row menu
   calls — D.showVersions / D.copyShareLink — loads that module on first use
   and supplies this surface's transport, catalogue keys and focus target.

   Endpoints (unchanged):
     POST /api/files/versions/list       {path, bucket?, scope}
     POST /api/files/versions/restore    {path, version, bucket?, scope}
     POST /api/files/share-link          {bucket?, path, scope} -> {token, url} */
(function () {
    var A = window.GBAssistant;
    var D = window.GBDrive;
    if (!D) { console.error("[drive] 06_drive.js not loaded"); return; }

    var SHARED = "/suite/drive/modules/97_file_actions.js";
    /* The shared module speaks the catalogue keys the Drive app uses; this
       surface keeps its own drive.* keys so the wording does not change. */
    var KEYS = {
        "versions-title": "drive.version-history",
        "versions-loading": "drive.versions-loading",
        "versions-empty": "drive.versions-empty",
        "action-restore": "drive.versions-restore",
        "drive-close": "drive.close",
        "drive-creating-secure-link": "drive.link-creating",
        "drive-versions-failed": "drive.versions-failed",
        "drive-versions-restore-failed": "drive.versions-restore-failed",
        "drive-version-restored": "drive.versions-restored",
        "drive-link-copied": "drive.link-copied",
        "drive-copy-failed": "drive.copy-failed",
        "drive-link-failed": "drive.link-failed",
        "drive-share-link-title": "drive.share-link-title",
        "app-copy-link": "drive.copy-link"
    };
    var DENIED = {
        "drive-versions-failed": "drive.versions-denied",
        "drive-versions-restore-failed": "drive.versions-restore-denied",
        "drive-link-failed": "drive.link-denied"
    };
    var refusal = null;
    var loading = null;
    var instance = null;

    /* A foreign bucket answers 403. The shared dialog has one failure message
       per action, so the status of the request that just failed picks the
       "no permission" wording this surface used before. */
    function t(key, fallback) {
        if (refusal && refusal.status === 403 && DENIED[key]) return A.t(DENIED[key], fallback);
        return A.t(KEYS[key] || key, fallback);
    }

    function transport(endpoint, payload) {
        refusal = null;
        return D.req(endpoint, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload)
        }).catch(function (error) {
            refusal = error || null;
            throw error;
        });
    }

    function shared() {
        if (window.GBDriveFileActions) return Promise.resolve(window.GBDriveFileActions);
        if (loading) return loading;
        loading = new Promise(function (resolve, reject) {
            var el = document.createElement("script");
            el.src = SHARED;
            el.onload = function () {
                if (window.GBDriveFileActions) resolve(window.GBDriveFileActions);
                else reject(new Error("GBDriveFileActions missing after " + SHARED));
            };
            el.onerror = function () { reject(new Error("could not load " + SHARED)); };
            (document.head || document.body).appendChild(el);
        });
        loading.catch(function () { loading = null; });
        return loading;
    }

    function actions() {
        if (instance) return instance;
        instance = window.GBDriveFileActions.create({
            req: transport,
            t: t,
            locale: A.locale,
            bucket: function () { return D.bucket || undefined; },
            scope: function () { return D.scope; },
            onRestored: function () {
                if (typeof D.refreshFiles === "function") D.refreshFiles();
            },
            /* A restore re-renders the list, so the button that opened the
               dialog may be gone: return focus to the first row menu. */
            focusFallback: function () {
                return document.querySelector(".gb-drv-row .gb-drv-row-menu");
            }
        });
        return instance;
    }

    function report(key, fallback, error) {
        if (window.gbLogError) window.gbLogError(error, "assistant:drive-history");
        if (typeof D.showToast === "function") D.showToast(t(key, fallback), "error");
    }

    D.showVersions = function (path, name) {
        shared().then(function () {
            actions().versions({
                path: path,
                name: name,
                returnFocus: document.activeElement
            });
        }).catch(function (error) {
            report("drive-versions-failed", "Could not load the version history.", error);
        });
    };

    D.copyShareLink = function (path) {
        shared().then(function () {
            actions().share({ path: path });
        }).catch(function (error) {
            report("drive-link-failed", "Could not create the share link.", error);
        });
    };
})();
