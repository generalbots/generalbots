(function () {
    "use strict";
    /*
     * Canvas server-board actions: save a version and work with comments.
     * Drive/project boards stay local until one of these actions runs; the
     * first call creates the board in the server API and remembers its id.
     */
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!C) return;

    var UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function csrfToken() {
        var match = String((document && document.cookie) || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        return match ? decodeURIComponent(match[1]) : "";
    }

    function api(url, opts) {
        opts = opts || {};
        var method = opts.method || "GET";
        var headers = Object.assign({ Accept: "application/json" }, opts.headers || {});
        if (opts.body !== undefined) headers["Content-Type"] = "application/json";
        var security = window.GBSecurity;
        if (security && typeof security.buildAuthHeaders === "function") {
            headers = security.buildAuthHeaders(headers) || headers;
        }
        if (method !== "GET" && !headers["X-CSRF-Token"]) {
            var token = csrfToken();
            if (token) headers["X-CSRF-Token"] = token;
        }
        var request = { method: method, headers: headers, credentials: "same-origin", body: opts.body };
        var sender = window.GBSession && typeof window.GBSession.fetch === "function"
            ? window.GBSession.fetch.bind(window.GBSession)
            : fetch;
        return sender(url, request).then(function (response) {
            if (!response.ok) throw new Error("Canvas request failed (" + response.status + ")");
            if (response.status === 204) return null;
            return response.json();
        });
    }

    function boardRoot() {
        return (C.byId && C.byId("canvas-app-root")) || document.getElementById("canvas-app-root");
    }

    function readCanvasId() {
        if (C._serverCanvasId && UUID.test(String(C._serverCanvasId))) return String(C._serverCanvasId);
        var params = window.__gbAppParams__ || {};
        var query = new URLSearchParams(window.location.search || "");
        var root = boardRoot();
        var candidates = [
            params.canvasId, params.canvas, params.canvas_id,
            query.get("canvasId"), query.get("canvas"), query.get("canvas_id"),
            root && root.dataset ? root.dataset.canvasId : ""
        ];
        for (var i = 0; i < candidates.length; i += 1) {
            var value = candidates[i] ? String(candidates[i]).trim() : "";
            if (UUID.test(value)) return value;
        }
        return "";
    }

    function rememberCanvasId(id) {
        C._serverCanvasId = id;
        var root = boardRoot();
        if (root && root.dataset) root.dataset.canvasId = id;
    }

    function canvasTitle() {
        var input = C.byId ? C.byId("canvas-name") : document.getElementById("canvas-name");
        var title = String((input && input.value) || "").trim().replace(/\.draw$/i, "");
        return title || "Untitled Canvas";
    }

    function setStatus(text) {
        var status = C.byId ? C.byId("save-status") : document.getElementById("save-status");
        if (status) status.textContent = text;
    }

    function apiElementType(type) {
        var value = String(type || "").toLowerCase();
        if (value === "pencil" || value === "brush" || value === "eraser") return "freehand_path";
        if (["rectangle", "ellipse", "line", "arrow", "connector", "text", "image", "sticky", "frame"].indexOf(value) !== -1) return value;
        return "rectangle";
    }

    function pathData(points) {
        if (!Array.isArray(points) || !points.length) return undefined;
        return points.map(function (point, index) {
            var x = Number(point && point.x) || 0;
            var y = Number(point && point.y) || 0;
            return (index === 0 ? "M " : "L ") + x + " " + y;
        }).join(" ");
    }

    function apiElement(element, index) {
        var properties = {};
        if (element.fill !== undefined) properties.fill_color = element.fill;
        if (element.stroke !== undefined) properties.stroke_color = element.stroke;
        if (element.strokeWidth !== undefined) properties.stroke_width = Number(element.strokeWidth) || 2;
        if (element.opacity !== undefined) properties.opacity = Number(element.opacity);
        if (element.text !== undefined) properties.text = String(element.text);
        if (element.fontSize !== undefined) properties.font_size = Number(element.fontSize) || 18;
        var imageUrl = element.img && element.img.src ? element.img.src : element.imgSrc;
        if (imageUrl) properties.image_url = imageUrl;
        var path = pathData(element.points);
        if (path) properties.path_data = path;
        return {
            element_type: apiElementType(element.type),
            x: Number(element.x) || 0,
            y: Number(element.y) || 0,
            width: Number(element.width) || 0,
            height: Number(element.height) || 0,
            rotation: Number(element.rotation) || 0,
            z_index: index + 1,
            properties: properties
        };
    }

    function currentElements() {
        if (typeof C.getCanvasElements === "function") return C.getCanvasElements() || [];
        return Array.isArray(C.elements) ? C.elements : [];
    }

    function ensureBoard() {
        var existing = readCanvasId();
        if (existing) return Promise.resolve(existing);
        var elements = currentElements().map(apiElement);
        var body = {
            name: canvasTitle(),
            width: 1920,
            height: 1080,
            elements: elements
        };
        return api("/api/canvas", { method: "POST", body: JSON.stringify(body) }).then(function (board) {
            if (!board || !board.id) throw new Error("Canvas response has no id");
            rememberCanvasId(board.id);
            return board.id;
        });
    }

    C.saveCanvasVersion = function saveCanvasVersion() {
        return ensureBoard().then(function (id) {
            var url = "/api/canvas/" + encodeURIComponent(id) + "/versions?name=" + encodeURIComponent(canvasTitle());
            var body = {
                name: canvasTitle(),
                elements: currentElements().map(apiElement)
            };
            return api(url, { method: "POST", body: JSON.stringify(body) });
        }).then(function () {
            setStatus(t("canvas-version-saved", "Version saved"));
            return true;
        }).catch(function () {
            setStatus(t("canvas-version-failed", "Could not save version"));
            return false;
        });
    };

    function make(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined) node.textContent = text;
        return node;
    }

    function ensureCommentsModal() {
        var existing = document.getElementById("canvas-comments-modal");
        if (existing) return existing;
        var modal = make("div", "modal hidden");
        modal.id = "canvas-comments-modal";
        var content = make("div", "modal-content canvas-comments-modal");
        var head = make("div", "modal-header");
        head.appendChild(make("h3", "", t("canvas-comments-title", "Comments")));
        var close = make("button", "btn-close", "×");
        close.type = "button";
        close.setAttribute("aria-label", t("action-close", "Close"));
        close.onclick = function () { modal.classList.add("hidden"); };
        head.appendChild(close);
        content.appendChild(head);
        var list = make("div", "canvas-comments-list");
        list.id = "canvas-comments-list";
        content.appendChild(list);
        var input = make("textarea", "canvas-comments-input");
        input.id = "canvas-comment-input";
        input.rows = 3;
        input.placeholder = t("canvas-comment-placeholder", "Add a comment...");
        content.appendChild(input);
        var actions = make("div", "modal-actions");
        var cancel = make("button", "btn-secondary", t("action-cancel", "Cancel"));
        cancel.type = "button";
        cancel.onclick = function () { modal.classList.add("hidden"); };
        var send = make("button", "btn-primary", t("canvas-comment-send", "Comment"));
        send.type = "button";
        send.onclick = function () { submitComment(); };
        actions.appendChild(cancel);
        actions.appendChild(send);
        content.appendChild(actions);
        modal.appendChild(content);
        (boardRoot() || document.body).appendChild(modal);
        return modal;
    }

    function commentNode(comment, canvasId) {
        var row = make("div", "canvas-comment" + (comment.resolved ? " resolved" : ""));
        row.appendChild(make("div", "canvas-comment-body", String(comment.content || "")));
        if (comment.resolved) {
            row.appendChild(make("span", "canvas-comment-status", t("canvas-comment-resolved", "Resolved")));
        } else {
            var resolve = make("button", "btn-xs btn-secondary", t("canvas-comment-resolve", "Resolve"));
            resolve.type = "button";
            resolve.onclick = function () {
                api("/api/canvas/" + encodeURIComponent(canvasId) + "/comments/" + encodeURIComponent(comment.id) + "/resolve", {
                    method: "PUT"
                }).then(function () { return loadComments(canvasId); }).catch(function () {});
            };
            row.appendChild(resolve);
        }
        return row;
    }

    function loadComments(canvasId) {
        var list = document.getElementById("canvas-comments-list");
        if (!list) return Promise.resolve();
        return api("/api/canvas/" + encodeURIComponent(canvasId) + "/comments").then(function (comments) {
            list.textContent = "";
            var rows = Array.isArray(comments) ? comments : [];
            if (!rows.length) {
                list.appendChild(make("div", "canvas-comments-empty", t("canvas-comment-empty", "No comments yet")));
                return;
            }
            rows.forEach(function (comment) {
                list.appendChild(commentNode(comment, canvasId));
            });
        }).catch(function () {
            list.textContent = "";
            list.appendChild(make("div", "canvas-comments-empty", t("canvas-comment-load-failed", "Could not load comments")));
        });
    }

    function submitComment() {
        var input = document.getElementById("canvas-comment-input");
        var content = input ? String(input.value || "").trim() : "";
        if (!content) return Promise.resolve(false);
        return ensureBoard().then(function (id) {
            return api("/api/canvas/" + encodeURIComponent(id) + "/comments", {
                method: "POST",
                body: JSON.stringify({ content: content })
            }).then(function () {
                if (input) input.value = "";
                return loadComments(id);
            });
        }).then(function () {
            return true;
        }).catch(function () {
            setStatus(t("canvas-comment-failed", "Could not add comment"));
            return false;
        });
    }

    C.openCanvasComments = function openCanvasComments() {
        ensureCommentsModal().classList.remove("hidden");
        return ensureBoard().then(function (id) {
            return loadComments(id);
        }).catch(function () {
            var list = document.getElementById("canvas-comments-list");
            if (list) {
                list.textContent = "";
                list.appendChild(make("div", "canvas-comments-empty", t("canvas-comment-load-failed", "Could not load comments")));
            }
        });
    };

    C.submitCanvasComment = submitComment;

    window.saveCanvasVersion = function () {
        var board = window._canvasApp;
        if (!board || typeof board.saveCanvasVersion !== "function") return Promise.resolve(false);
        return board.saveCanvasVersion();
    };
    window.openCanvasComments = function () {
        var board = window._canvasApp;
        if (!board || typeof board.openCanvasComments !== "function") return Promise.resolve();
        return board.openCanvasComments();
    };
    window.submitCanvasComment = function () {
        var board = window._canvasApp;
        if (!board || typeof board.submitCanvasComment !== "function") return Promise.resolve(false);
        return board.submitCanvasComment();
    };
})();
