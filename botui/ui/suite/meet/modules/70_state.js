(function () {
    "use strict";

    var MM = (window.GBMeetMessaging = window.GBMeetMessaging || {});
    MM.base = "/api/meet/conversations";

    MM.state = {
        rooms: [],
        roomId: null,
        members: [],
        messages: [],
        threadRoot: null,
        threadMessages: [],
        mentions: [],
        mounted: false,
        sending: false
    };

    MM.t = function (key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    };

    MM.escape = function (value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    };

    MM.authHeaders = function (extra) {
        var headers = Object.assign({}, extra || {});
        var token =
            window.localStorage.getItem("gb-access-token") ||
            window.sessionStorage.getItem("gb-access-token");
        if (token) headers.Authorization = "Bearer " + token;
        return headers;
    };

    MM.api = async function (path, options) {
        var opts = options || {};
        var headers = MM.authHeaders(Object.assign({ Accept: "application/json" }, opts.headers || {}));
        if (opts.body !== undefined && !(opts.body instanceof FormData)) {
            headers["Content-Type"] = "application/json";
        }
        var request = window.GBSession && typeof window.GBSession.fetch === "function"
            ? window.GBSession.fetch.bind(window.GBSession) : window.fetch.bind(window);
        var response = await request(MM.base + path, {
            method: opts.method || "GET",
            headers: headers,
            credentials: "same-origin",
            body: opts.body === undefined ? undefined : opts.body
        });
        var payload = null;
        try {
            payload = await response.json();
        } catch (error) {
            payload = null;
        }
        if (!response.ok) {
            var failure = new Error("request failed");
            failure.status = response.status;
            failure.code = payload && payload.error_code ? payload.error_code : "internal_error";
            failure.messageKey = payload && payload.message_key ? payload.message_key : "meet-error-internal";
            throw failure;
        }
        return payload;
    };

    MM.errorText = function (error) {
        var key = error && error.messageKey ? error.messageKey : "meet-error-internal";
        var fallback = MM.t("meet-error-internal", "Something went wrong");
        return MM.t(key, fallback);
    };

    MM.draftKey = function (roomId, threadRoot) {
        return "meet:draft:" + roomId + ":" + (threadRoot || "root");
    };

    MM.saveDraft = function (roomId, threadRoot, text) {
        if (!roomId) return;
        try {
            var key = MM.draftKey(roomId, threadRoot);
            if (text && text.trim()) window.localStorage.setItem(key, text);
            else window.localStorage.removeItem(key);
        } catch (error) {
            void error;
        }
    };

    MM.loadDraft = function (roomId, threadRoot) {
        if (!roomId) return "";
        try {
            return window.localStorage.getItem(MM.draftKey(roomId, threadRoot)) || "";
        } catch (error) {
            void error;
            return "";
        }
    };

    MM.clearDraft = function (roomId, threadRoot) {
        MM.saveDraft(roomId, threadRoot, "");
    };

    MM.formatTime = function (iso) {
        var date = new Date(iso);
        if (isNaN(date.getTime())) return "";
        return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    };

    MM.roomById = function (roomId) {
        var found = null;
        MM.state.rooms.forEach(function (room) {
            if (room.id === roomId) found = room;
        });
        return found;
    };

    /** Reads a picked file as bare base64 (no data: prefix) for Drive writes. */
    MM.readBase64 = function (file) {
        return new Promise(function (resolve, reject) {
            var reader = new FileReader();
            reader.onload = function () {
                var result = String(reader.result || "");
                resolve(result.indexOf(",") >= 0 ? result.split(",")[1] : result);
            };
            reader.onerror = function () {
                reject(new Error("read_failed"));
            };
            reader.readAsDataURL(file);
        });
    };

    MM.setStatus = function (text) {
        var status = document.getElementById("mm-status");
        if (status) status.textContent = text || "";
    };
})();
