"use strict";

/* Download, share and blob helpers for the current media. */

async function plFetchCurrentBlob() {
    if (!PL.current) throw new Error(plTr("player-no-file", "No file selected"));
    const response = await plFetch("/api/files/download-binary", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ path: PL.current.path, scope: PL_SCOPE }),
    });
    if (!response.ok) throw new Error(plHttpMessage(response.status, null));
    return response.blob();
}

async function plDownloadCurrent() {
    if (!PL.current) return;
    try {
        const blob = await plFetchCurrentBlob();
        const url = URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = PL.current.name || "download";
        document.body.appendChild(link);
        link.click();
        document.body.removeChild(link);
        setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (error) {
        plAnnounce(plTr("player-download-failed", "Download failed: {error}", { error: error.message }), "error");
    }
}

function plShareCurrent() {
    if (!PL.current) return;
    const url =
        window.location.origin +
        "/player?scope=" +
        encodeURIComponent(PL_SCOPE) +
        "&path=" +
        encodeURIComponent(PL.current.path);
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        navigator.clipboard
            .writeText(url)
            .then(() => plAnnounce(plTr("player-share-copied", "Link copied to clipboard.")))
            .catch(() => plAnnounce(plTr("player-share-failed", "Could not copy the link."), "error"));
    } else {
        plAnnounce(plTr("player-share-failed", "Could not copy the link."), "error");
    }
}
