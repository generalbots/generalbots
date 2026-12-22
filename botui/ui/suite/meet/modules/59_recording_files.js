"use strict";

(function () {
    var M = window.GBMeetInternal;
    var resources = new Set();

    function release(entry) {
        if (!resources.delete(entry)) return;
        entry.controller.abort();
        if (entry.video) {
            entry.video.pause();
            entry.video.removeAttribute("src");
            entry.video.load();
        }
        if (entry.url) URL.revokeObjectURL(entry.url);
        if (entry.timer) clearTimeout(entry.timer);
    }

    M.releaseRecordingFiles = function () {
        resources.forEach(release);
    };

    M.openRecordingFile = async function (path, popup, failed) {
        var entry = { controller: new AbortController() };
        resources.add(entry);
        try {
            var target = new URL(path, window.location.origin);
            if (target.origin !== window.location.origin || !target.pathname.startsWith("/api/meet/rooms/")) {
                throw new Error("Invalid recording destination");
            }
            if (!popup) target.searchParams.set("download", "1");
            var source = target.href;
            if (popup) {
                popup.opener = null;
                popup.addEventListener("pagehide", function () { release(entry); }, { once: true });
            }
            // Cookie sessions can stream directly. Bearer clients use a
            // credentialed request and a short-lived local media URL.
            if (window.GBSession?.token?.() || window.GBSecurity?.getToken?.()) {
                var init = {
                    mode: "same-origin", credentials: "same-origin", redirect: "error",
                    cache: "no-store", signal: entry.controller.signal
                };
                var response = await (window.GBSession?.fetch
                    ? window.GBSession.fetch(source, init) : fetch(source, init));
                if (!response.ok) throw new Error("HTTP " + response.status);
                var blob = await response.blob();
                if (!resources.has(entry)) return;
                source = entry.url = URL.createObjectURL(new Blob([blob], { type: "video/webm" }));
            }
            if (popup) {
                if (popup.closed || popup.location.href !== "about:blank") { release(entry); return; }
                var video = entry.video = popup.document.createElement("video");
                video.src = source;
                video.controls = true;
                video.autoplay = true;
                video.style.width = "100%";
                video.style.height = "100vh";
                popup.document.body.appendChild(video);
            } else {
                var link = document.createElement("a");
                link.href = source;
                link.download = "recording.webm";
                link.referrerPolicy = "no-referrer";
                document.body.appendChild(link);
                link.click();
                link.remove();
                entry.timer = setTimeout(function () { release(entry); }, 60000);
            }
        } catch (error) {
            if (!resources.has(entry)) return;
            release(entry);
            if (popup && !popup.closed) popup.close();
            failed(error);
        }
    };
})();
