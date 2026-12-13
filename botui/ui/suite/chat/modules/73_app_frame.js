(function () {
    "use strict";

    var MAX_LIVE = 2;
    var MAX_MESSAGE_BYTES = 256 * 1024;
    var MAX_MESSAGES_PER_SECOND = 20;
    var live = [];
    var contextStore = Object.create(null);

    function safeTitle(value) {
        return String(value == null ? "App" : value).slice(0, 120);
    }

    function frameOrigin(url) {
        try {
            return new URL(url, window.location.href).origin;
        } catch (e) {
            return "null";
        }
    }

    function createFrameHost(payload) {
        var card = document.createElement("section");
        card.className = "gb-app-card";

        var head = document.createElement("header");
        head.className = "gb-app-head";
        var title = document.createElement("span");
        title.className = "gb-app-title";
        title.textContent = safeTitle(payload.title);
        var status = document.createElement("span");
        status.className = "gb-app-status";
        status.textContent = gbT("chat-loading", "Loading…");
        status.setAttribute("role", "status");

        var reload = document.createElement("button");
        reload.type = "button";
        reload.className = "gb-app-btn";
        reload.textContent = gbT("chat-reload", "Reload");
        var expand = document.createElement("button");
        expand.type = "button";
        expand.className = "gb-app-btn";
        expand.textContent = (typeof gbT === "function") ? gbT("chat-expand", "Expand") : "Expand";
        var stop = document.createElement("button");
        stop.type = "button";
        stop.className = "gb-app-btn";
        stop.textContent = gbT("chat-stop-button", "Stop");

        head.appendChild(title);
        head.appendChild(status);
        head.appendChild(reload);
        head.appendChild(expand);
        head.appendChild(stop);

        var body = document.createElement("div");
        body.className = "gb-app-body";

        var poster = document.createElement("button");
        poster.type = "button";
        poster.className = "gb-app-poster";
        poster.textContent = gbT("chat-app-paused-to-save-resources-click-to-resume", "App paused to save resources. Click to resume.");
        poster.hidden = true;

        card.appendChild(head);
        card.appendChild(body);
        card.appendChild(poster);
        return { card: card, body: body, status: status, poster: poster, payload: payload };
    }

    function parseUrl(value) {
        try {
            return new URL(value, window.location.href);
        } catch (e) {
            return null;
        }
    }

    function desktopAssetOrigin(value) {
        var url = parseUrl(value);
        if (!url) return false;
        var scheme = url.protocol;
        if (scheme === "tauri:" || scheme === "asset:" || scheme === "file:" || scheme === "about:") {
            return true;
        }
        return url.hostname === "tauri.localhost" || url.hostname === "asset.localhost";
    }

    function loopbackHost(value) {
        var url = parseUrl(value);
        if (!url) return false;
        if (url.protocol !== "http:" && url.protocol !== "https:") return false;
        var host = url.hostname;
        return host === "127.0.0.1" || host === "localhost" || host === "::1" ||
            host === "[::1]" || host === "0.0.0.0";
    }

    function serverOrigin() {
        var configured = typeof window.__GB_SERVER_ORIGIN__ === "string" ? window.__GB_SERVER_ORIGIN__ : "";
        return (configured || "http://127.0.0.1:8080").replace(/\/+$/, "");
    }

    function rewriteToServerOrigin(value) {
        var url = parseUrl(value);
        if (!url) return value;
        return serverOrigin() + url.pathname + url.search + url.hash;
    }

    function preferInline(payload, pageHref) {
        if (!payload || !payload.url) return false;
        if (!loopbackHost(payload.url)) return false;
        var page = pageHref || window.location.href;
        if (desktopAssetOrigin(page)) return !!payload.html_base64;
        return !loopbackHost(page);
    }

    function frameSource(payload, pageHref) {
        if (!payload || !payload.url) return null;
        var page = pageHref || window.location.href;
        if (preferInline(payload, page)) return null;
        if (desktopAssetOrigin(page) && loopbackHost(payload.url)) {
            return rewriteToServerOrigin(payload.url);
        }
        return payload.url;
    }

    function mountFrame(host) {
        if (host.frame) return;
        host.poster.hidden = true;
        host.mountedAt = Date.now();
        var payload = host.payload;
        var source = frameSource(payload);
        if (!source && payload.html_base64) {
            try {
                var binary = window.atob(payload.html_base64);
                var bytes = new Uint8Array(binary.length);
                for (var i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
                source = URL.createObjectURL(new Blob([bytes], { type: "text/html" }));
                host.blobUrl = source;
            } catch (e) {
                host.status.textContent = gbT("chat-app-payload-is-invalid", "App payload is invalid");
                return;
            }
        }
        if (!source) {
            host.status.textContent = gbT("chat-app-has-no-resource", "App has no resource");
            return;
        }
        var frame = document.createElement("iframe");
        frame.className = "gb-app-frame";
        frame.setAttribute("sandbox", "allow-scripts");
        frame.setAttribute("title", safeTitle(payload.title));
        frame.setAttribute("referrerpolicy", "no-referrer");
        frame.dataset.origin = frameOrigin(source);
        frame.src = source;
        if (payload.url && !host.blobUrl) {
            fetch(source, { mode: "no-cors", credentials: "omit" }).catch(function () {
                var text = "App could not be reached";
                var current = host.status.textContent;
                if (current === "Loading…" || current === "Starting…" || current === "Running") {
                    host.status.textContent = text;
                }
                if (window.GBToasts && typeof GBToasts.show === "function") {
                    GBToasts.show("Generated app", text + " (" + frameOrigin(source) + ").", "error");
                }
            });
        }
        frame.addEventListener("load", function () {
            host.status.textContent = gbT("chat-starting", "Starting…");
            sendInitialize(host);
            setTimeout(function () {
                if (host.status.textContent === "Starting…") {
                    host.status.textContent = gbT("chat-running", "Running");
                }
            }, 1200);
        });
        host.body.appendChild(frame);
        host.frame = frame;
        live.push(host);
        enforceLiveCap();
    }

    function unloadFrame(host) {
        if (!host.frame) return;
        try { host.frame.remove(); } catch (e) { window.gbLogError ? gbLogError(e, "unloadFrame") : console.error("unloadFrame", e); }
        host.frame = null;
        if (host.blobUrl) {
            URL.revokeObjectURL(host.blobUrl);
            host.blobUrl = null;
        }
        var index = live.indexOf(host);
        if (index >= 0) live.splice(index, 1);
        host.poster.hidden = false;
        host.status.textContent = gbT("chat-paused", "Paused");
    }

    function enforceLiveCap() {
        while (live.length > MAX_LIVE) {
            var oldest = live.shift();
            if (oldest && oldest.frame) unloadFrame(oldest);
        }
    }

    function rpc(id, method, params) {
        return { jsonrpc: "2.0", id: id, method: method, params: params || {} };
    }

    function notify(method, params) {
        return { jsonrpc: "2.0", method: method, params: params || {} };
    }

    function send(host, message) {
        if (!host.frame || !host.frame.contentWindow) return;
        try {
            host.frame.contentWindow.postMessage(message, "*");
        } catch (e) {
            host.status.textContent = gbT("chat-bridge-unavailable", "Bridge unavailable");
        }
    }

    function sendInitialize(host) {
        host.nextId = 1;
        send(host, rpc(host.nextId, "ui/initialize", {
            protocolVersion: "2025-06-18",
            appInfo: { name: "General Bots", version: "1" },
            appCapabilities: {
                tools: { listChanged: false },
                resources: {},
                prompts: {},
            },
            hostInfo: { name: "General Bots chat", version: "1" },
            hostCapabilities: {
                sandbox: { mode: "opaque" },
                openLinks: {},
            },
        }));
    }

    async function handleUiMessage(host, message) {
        var method = message.method || "";
        var params = message.params || {};
        if (method === "ui/message") {
            var text = params.content && params.content.type === "text"
                ? params.content.text
                : params.text || "";
            if (text && typeof window.sendMessage === "function") {
                window.sendMessage(String(text).slice(0, 8000));
            }
            return true;
        }
        if (method === "ui/update-model-context") {
            contextStore[host.payload.surface_id || "app"] = params;
            window.dispatchEvent(new CustomEvent("gb-app-context", {
                detail: { surface_id: host.payload.surface_id, context: params },
            }));
            return true;
        }
        if (method === "ui/resource-teardown") {
            unloadFrame(host);
            return true;
        }
        if (method === "tools/call") {
            var name = params.name || "";
            host.status.textContent = gbT("chat-waiting-for-approval", "Waiting for approval…");
            var confirmed = await (window.GBModal||{confirm:confirm}).confirm(
                "The app wants to run '" + name + "'. This will be sent to the assistant and requires your consent."
            );
            if (live.indexOf(host) < 0) return false;
            if (!confirmed) {
                host.status.textContent = gbT("chat-tool-call-denied", "Tool call denied");
                return true;
            }
            if (typeof window.ChatSend === "object" && window.ChatSend.sendStructured) {
                window.ChatSend.sendStructured({
                    action: "app_tool",
                    surface_id: host.payload.surface_id,
                    values: { tool: name, arguments: JSON.stringify(params.arguments || {}) },
                });
            }
            host.status.textContent = gbT("chat-sent-to-the-assistant", "Sent to the assistant");
            return true;
        }
        return false;
    }

    async function onMessage(event) {
        var host = null;
        for (var i = 0; i < live.length; i += 1) {
            if (live[i].frame && live[i].frame.contentWindow === event.source) {
                host = live[i];
                break;
            }
        }
        if (!host) return;
        var expected = host.frame.dataset.origin || "null";
        var incoming = event.origin || "null";
        if (expected !== incoming) return;
        var size = typeof event.data === "string" ? event.data.length : 0;
        if (size > MAX_MESSAGE_BYTES) return;
        var now = Date.now();
        host.hits = (host.hits || []).filter(function (time) { return now - time < 1000; });
        if (host.hits.length >= MAX_MESSAGES_PER_SECOND) return;
        host.hits.push(now);

        var message = event.data;
        if (typeof message === "string") {
            try { message = JSON.parse(message); } catch (e) { return; }
        }
        if (!message || message.jsonrpc !== "2.0") return;

        if (message.id && message.result) {
            if (message.result.hostCapabilities || message.result.appCapabilities) {
                host.status.textContent = (window.i18n && typeof window.i18n.t === "function" && window.i18n.t("chat-ready") !== "chat-ready") ? window.i18n.t("chat-ready") : "Ready";
                send(host, notify(gbT("chat-notify-ui-notifications-initialized", "ui/notifications/initialized"), {}));
            }
            return;
        }
        if (message.method) {
            var handled = await handleUiMessage(host, message);
            if (handled && message.id) {
                send(host, { jsonrpc: "2.0", id: message.id, result: {} });
            }
        }
    }

    function render(payload, rootEl) {
        var root = rootEl || document.getElementById("messages");
        if (!root || !payload) return null;
        var host = createFrameHost(payload);
        host.card._gbAppHost = host;
        root.appendChild(host.card);

        host.card.querySelector(".gb-app-btn:nth-of-type(1)").addEventListener("click", function () {
            unloadFrame(host);
            mountFrame(host);
        });
        host.card.querySelector(".gb-app-btn:nth-of-type(2)").addEventListener("click", function () {
            var expandBtn = host.card.querySelector(".gb-app-btn:nth-of-type(2)");
            if (window.GBArtifactOverlay) {
                window.GBArtifactOverlay.toggle(host.card, expandBtn, {
                    label: safeTitle(payload.title),
                });
                return;
            }
            host.card.classList.toggle("expanded");
        });
        host.card.querySelector(".gb-app-btn:nth-of-type(3)").addEventListener("click", function () {
            host.stopped = true;
            unloadFrame(host);
            host.status.textContent = gbT("chat-stopped", "Stopped");
            host.poster.hidden = true;
        });
        host.poster.addEventListener("click", function () {
            host.poster.hidden = true;
            mountFrame(host);
        });

        if ("IntersectionObserver" in window) {
            host.observer = new IntersectionObserver(function (entries) {
                entries.forEach(function (entry) {
                    if (entry.isIntersecting) {
                        if (!host.stopped && !host.frame) mountFrame(host);
                        return;
                    }
                    if (host.frame && Date.now() - (host.mountedAt || 0) > 2500) {
                        unloadFrame(host);
                    }
                });
            }, { rootMargin: "200px" });
            host.observer.observe(host.card);
        }
        mountFrame(host);
        return host.card;
    }

    window.addEventListener("message", onMessage);

    window.AppFrame = {
        render: render,
        prefersInline: preferInline,
        frameSource: frameSource,
        loopbackHost: loopbackHost,
        desktopAssetOrigin: desktopAssetOrigin,
        serverOrigin: serverOrigin,
        renderFromFrame: function (frame, rootEl) {
            var payload = frame && frame.data ? frame.data.payload || {} : {};
            return render(payload, rootEl);
        },
        liveCount: function () { return live.length; },
        context: function (surfaceId) { return contextStore[surfaceId] || null; },
    };
})();
