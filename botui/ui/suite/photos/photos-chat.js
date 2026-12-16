/* #3546 — contextual Chat for the wallpaper preview.
 * Only the fit mode and the aspect ratio reach the panel: no personal image,
 * metadata, location or file link. Nothing is sent automatically. */
(function () {
    "use strict";

    function t(key, fallback) {
        try {
            return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback;
        } catch (error) {
            return fallback;
        }
    }

    function ratio(image) {
        var w = image && image.naturalWidth ? Number(image.naturalWidth) : 0;
        var h = image && image.naturalHeight ? Number(image.naturalHeight) : 0;
        if (!w || !h) return "";
        var gcd = function (a, b) { return b ? gcd(b, a % b) : a; };
        var d = gcd(Math.round(w), Math.round(h)) || 1;
        return Math.round(w / d) + ":" + Math.round(h / d);
    }

    function context() {
        var image = document.getElementById("photosLbImg");
        var fit = image && image.style && image.style.objectFit ? image.style.objectFit : "cover";
        var shape = ratio(image);
        return [t("photos-chat-fit", "fit") + ": " + fit, shape ? t("photos-chat-ratio", "ratio") + ": " + shape : ""]
            .filter(Boolean)
            .join(" \u00b7 ");
    }

    window.GBPhotosChat = {
        open: function () {
            var host = document.getElementById("photosChat");
            if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") return false;
            window.GBEntityChat.attach(host, {
                id: "photos",
                entity: { type: "app", id: "photos", name: t("photos-chat-title", "Photos assistant") },
                context: context(),
                question: t("photos-chat-question", "Help me choose the best fit"),
                recheck: function () {
                    // Re-check that the gallery itself is still reachable; the
                    // image identity is never part of this request.
                    return fetch("/suite/photos/photos.html", { credentials: "same-origin" })
                        .then(function (response) { return response.status !== 401; })
                        .catch(function () { return false; });
                }
            });
            var field = host.querySelector(".gb-entity-question");
            if (field) field.focus();
            return true;
        }
    };

    var trigger = document.getElementById("photosChatOpen");
    if (trigger) trigger.addEventListener("click", function () { window.GBPhotosChat.open(); });
})();
