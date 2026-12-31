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
            if (!response.ok) {
                var error = new Error("Canvas request failed");
                error.status = response.status;
                throw error;
            }
            if (response.status === 204) return null;
            return response.json();
        });
    }

    function boardRoot() {
        return (C.byId && C.byId("canvas-app-root")) || document.getElementById("canvas-app-root");
    }

    function readCanvasId() {
        if (C._serverCanvasId !== undefined) return C._serverCanvasId;
        if (C.projectId || (C._fileCtx && C._fileCtx.path)) return "";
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
        if (C.loadCollaborators) C.loadCollaborators();
        var root = boardRoot();
        if (root && root.dataset) root.dataset.canvasId = id;
        if (!window.GBCollab || C.projectId || (C._fileCtx && C._fileCtx.path)) return;
        if (!C._boardSocket) {
            // The shared singleton may already belong to another document.
            C._boardSocket = new window.GBCollab.constructor();
            if (C.signal) C.signal.addEventListener("abort", function () { C._boardSocket.dispose(); });
            var history = C.saveHistory;
            C.saveHistory = function () {
                history.apply(C, arguments);
                if (C._boardSocket.connected && C._serverCanvasId === C._boardSocket.docId) {
                    C._boardSocket.send("edit", { elements: currentElements().map(apiElement) });
                }
            };
        }
        C._boardSocket.connect({
            app: "canvas", docId: id, host: root,
            collaboratorsEl: C.byId("collaborators"),
            onEdit: function (message) {
                if (C._openingBoard || message.canvas_id !== C._serverCanvasId || C.isDrawing) return;
                window.GBCanvasServerBoards.restore(C, message.elements);
            }
        });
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

    function errorText(error, key, fallback) {
        return error && (error.status === 403 || error.status === 401)
            ? t("canvas-board-denied", "Access denied") : t(key, fallback);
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
        var line = C.hasLineEndpoints && C.hasLineEndpoints(element);
        var layer = C.layerFor && C.layerFor(element);
        return {
            group: element.group ? String(element.group) : null,
            layer: layer ? String(layer.id) : null,
            layer_name: layer && layer.name,
            layer_hidden: !!(layer && layer.hidden),
            layer_locked: !!(layer && layer.locked),
            locked: !!element.locked,
            element_type: apiElementType(element.type),
            x: line ? element.x1 : Number(element.x) || 0,
            y: line ? element.y1 : Number(element.y) || 0,
            width: line ? element.x2 - element.x1 : Number(element.width) || 0,
            height: line ? element.y2 - element.y1 : Number(element.height) || 0,
            rotation: Number(element.rotation) || 0,
            z_index: index + 1,
            properties: properties
        };
    }

    function currentElements() {
        if (typeof C.getCanvasElements === "function") return C.getCanvasElements() || [];
        return Array.isArray(C.elements) ? C.elements : [];
    }

    var creating;
    function ensureBoard() {
        if (C._openingBoard || C._boardLoadFailed) return Promise.reject(new Error("Board unavailable"));
        if (creating) return creating;
        var existing = readCanvasId();
        if (existing) return Promise.resolve(existing);
        var previousId = C._serverCanvasId;
        var elements = currentElements().map(apiElement);
        var body = {
            name: canvasTitle(),
            width: 1920,
            height: 1080,
            elements: elements
        };
        creating = api("/api/canvas", { method: "POST", body: JSON.stringify(body) }).then(function (board) {
            if (!board || !UUID.test(board.id)) throw new Error("Canvas response has no id");
            if (previousId !== C._serverCanvasId || (C.signal && C.signal.aborted)) throw new Error("Board changed");
            rememberCanvasId(board.id);
            var picker = C.byId("canvas-open-board");
            if (picker && !C.projectId && !(C._fileCtx && C._fileCtx.path)) {
                var option = document.createElement("option");
                option.value = board.id;
                option.textContent = board.name || body.name;
                picker.appendChild(option);
                picker.hidden = false;
            }
            return board.id;
        }).finally(function () { creating = null; });
        return creating;
    }

    C.saveCanvasVersion = function saveCanvasVersion() {
        return ensureBoard().then(function (id) {
            var url = "/api/canvas/" + encodeURIComponent(id) + "/versions?name=" + encodeURIComponent(canvasTitle());
            var body = {
                name: canvasTitle(),
                elements: currentElements().map(apiElement)
            };
            return api(url, { method: "POST", body: JSON.stringify(body) });
        }).then(function (version) {
            if (!version || !version.version_number) throw new Error("Missing version");
            setStatus(t("canvas-version-saved", "Version saved"));
            return true;
        }).catch(function (error) {
            setStatus(errorText(error, "canvas-version-failed", "Could not save version"));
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
                }).then(function () { return loadComments(canvasId); }).catch(function (error) {
                    setStatus(errorText(error, "canvas-comment-resolve-failed", "Could not resolve comment"));
                });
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
            if (!Array.isArray(comments)) throw new Error("Invalid comments");
            var rows = comments;
            if (!rows.length) {
                list.appendChild(make("div", "canvas-comments-empty", t("canvas-comment-empty", "No comments yet")));
                return;
            }
            rows.forEach(function (comment) {
                list.appendChild(commentNode(comment, canvasId));
            });
        }).catch(function (error) {
            list.textContent = "";
            list.appendChild(make("div", "canvas-comments-empty", errorText(error, "canvas-comment-load-failed", "Could not load comments")));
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
        }).catch(function (error) {
            setStatus(errorText(error, "canvas-comment-failed", "Could not add comment"));
            return false;
        });
    }

    C.openCanvasComments = function openCanvasComments() {
        ensureCommentsModal().classList.remove("hidden");
        return ensureBoard().then(function (id) {
            return loadComments(id);
        }).catch(function (error) {
            var list = document.getElementById("canvas-comments-list");
            if (list) {
                list.textContent = "";
                list.appendChild(make("div", "canvas-comments-empty", errorText(error, "canvas-comment-load-failed", "Could not load comments")));
            }
        });
    };

    C.submitCanvasComment = submitComment;
    C.initServerBoards = function () {
        if (window.GBCanvasServerBoards) window.GBCanvasServerBoards.init(C, {
            api: api, readId: readCanvasId, remember: rememberCanvasId,
            status: setStatus, errorText: errorText, t: t,
            busy: function () { return !!creating; }
        });
    };
    if (C._booted) C.initServerBoards();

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
