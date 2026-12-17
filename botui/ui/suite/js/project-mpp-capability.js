"use strict";
/* #4267 — one capability check shared by Project desktop, mobile and Drive.
 * The compiled MPP14 reader is read-only; older generations and native write
 * stay unavailable until their own proofs exist. */
(function (window) {
    var CAPABILITY = {
        format: "mpp",
        generation: "MPP14",
        read: true,
        write: false,
        mime: "application/vnd.ms-project",
        extension: "mpp",
        supportedVersions: "MPP14 (Microsoft Project 2010 and later)"
    };

    function isMppName(name) {
        return /\.mpp$/i.test(String(name || ""));
    }

    function isMppFile(file) {
        if (!file) return false;
        if (typeof file === "string") return isMppName(file);
        var name = file.name || file.path || "";
        var type = String(file.type || file.mime || "").toLowerCase();
        return isMppName(name) || type === CAPABILITY.mime;
    }

    function canOpen(file) {
        return !!(CAPABILITY.read && isMppFile(file));
    }

    window.GBProjectMpp = {
        capability: CAPABILITY,
        isMppName: isMppName,
        isMppFile: isMppFile,
        canOpen: canOpen
    };
})(window);
