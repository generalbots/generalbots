(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var api = root.__gbBrowserApi || window.GBBrowser;
    if (!api || root.__gbBrowserCaptureBound) return;
    root.__gbBrowserCaptureBound = true;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function status(text, state) {
        if (typeof api.setBrowserStatus === "function") api.setBrowserStatus(text, state);
    }

    function authHeaders() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
                return window.GBSecurity.buildAuthHeaders({}) || {};
            }
            if (window.GBSession && typeof window.GBSession.token === "function") {
                var token = window.GBSession.token();
                if (token) return { Authorization: "Bearer " + token };
            }
        } catch (error) { void error; }
        return {};
    }

    function activeUrl() {
        if (typeof api.pageAt !== "function" || typeof api.activeTab !== "function") return "";
        var page = api.pageAt(api.activeTab());
        var url = page && page.url ? String(page.url).trim() : "";
        if (!url) {
            var input = root === document ? document.getElementById("browser-url") :
                root.querySelector("#browser-url");
            url = input ? String(input.value || "").trim() : "";
        }
        return /^https?:\/\//i.test(url) ? url : "";
    }

    function savePngBase64(base64) {
        if (!base64 || typeof atob !== "function" || typeof Blob !== "function") {
            throw new Error("capture unavailable");
        }
        var binary = atob(base64);
        var bytes = new Uint8Array(binary.length);
        for (var index = 0; index < binary.length; index += 1) {
            bytes[index] = binary.charCodeAt(index);
        }
        var blob = new Blob([bytes], { type: "image/png" });
        var href = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = href;
        link.download = "gb-browser-screenshot-" + Date.now() + ".png";
        link.click();
        setTimeout(function () { URL.revokeObjectURL(href); }, 1000);
    }

    function cleanupSession(id, capability) {
        if (!id || typeof fetch !== "function") return;
        var headers = authHeaders();
        if (capability) headers["X-Browser-Capability"] = capability;
        try {
            fetch("/api/browser/session/" + encodeURIComponent(id), {
                method: "DELETE",
                credentials: "same-origin",
                headers: headers
            }).catch(function () { void "cleanup"; });
        } catch (error) { void error; }
    }

    function captureOnServer(url) {
        if (typeof fetch !== "function") return Promise.reject(new Error("no fetch"));
        var headers = Object.assign({ "Content-Type": "application/json" }, authHeaders());
        return fetch("/api/browser/session", {
            method: "POST",
            credentials: "same-origin",
            headers: headers,
            body: JSON.stringify({ headless: true, url: url })
        }).then(function (response) {
            if (!response.ok) throw new Error("session " + response.status);
            return response.json();
        }).then(function (session) {
            var id = session && session.id;
            var capability = session && session.capability;
            if (!id) throw new Error("session missing");
            var shotHeaders = authHeaders();
            if (capability) shotHeaders["X-Browser-Capability"] = capability;
            return fetch("/api/browser/session/" + encodeURIComponent(id) + "/screenshot", {
                credentials: "same-origin",
                headers: shotHeaders
            }).then(function (response) {
                if (!response.ok) {
                    cleanupSession(id, capability);
                    throw new Error("screenshot " + response.status);
                }
                return response.json().then(function (data) {
                    cleanupSession(id, capability);
                    return data;
                }, function (error) {
                    cleanupSession(id, capability);
                    throw error;
                });
            }, function (error) {
                cleanupSession(id, capability);
                throw error;
            });
        });
    }

    function captureDesktopFallback() {
        if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) {
            return Promise.reject(new Error("unsupported"));
        }
        return navigator.mediaDevices.getDisplayMedia({ video: true }).then(function (stream) {
            return new Promise(function (resolve, reject) {
                var track = stream.getVideoTracks()[0];
                var video = document.createElement("video");
                video.srcObject = stream;
                video.play();
                video.onloadedmetadata = function () {
                    try {
                        var canvas = document.createElement("canvas");
                        canvas.width = video.videoWidth;
                        canvas.height = video.videoHeight;
                        var context = canvas.getContext("2d");
                        if (!context) {
                            track.stop();
                            reject(new Error("unsupported"));
                            return;
                        }
                        context.drawImage(video, 0, 0);
                        track.stop();
                        var link = document.createElement("a");
                        link.href = canvas.toDataURL("image/png");
                        link.download = "gb-browser-screenshot-" + Date.now() + ".png";
                        link.click();
                        resolve();
                    } catch (error) {
                        track.stop();
                        reject(error);
                    }
                };
                video.onerror = function () {
                    track.stop();
                    reject(new Error("video"));
                };
            });
        });
    }

    api.screenshot = function () {
        var url = activeUrl();
        if (!url) {
            status(t("browser-screenshot-no-page", "Open a page before taking a screenshot."), "warn");
            return;
        }
        status(t("browser-screenshot-capturing", "Capturing screenshot…"), "busy");
        captureOnServer(url).then(function (data) {
            savePngBase64(data && data.image_base64);
            status(t("browser-screenshot-saved", "Screenshot saved"), "success");
        }).catch(function () {
            captureDesktopFallback().then(function () {
                status(t("browser-screenshot-saved", "Screenshot saved"), "success");
            }).catch(function (error) {
                var name = error && error.name ? error.name : "";
                if (name === "NotAllowedError" || name === "AbortError") {
                    status(t("browser-screenshot-cancelled", "Screenshot cancelled"), "warn");
                } else if (name === "unsupported" || !navigator.mediaDevices) {
                    status(t("browser-screenshot-unsupported", "Screenshots are not supported here"), "warn");
                } else {
                    status(t("browser-screenshot-capture-failed", "Could not capture the screenshot."), "error");
                }
            });
        });
    };
})();
