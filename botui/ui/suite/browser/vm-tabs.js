(function () {
    "use strict";

    var DEFAULT_VM = "default";
    var POLL_MS = 5000;
    var strip = document.getElementById("browser-vm-tabs");
    var list = document.getElementById("browser-vm-tabs-list");
    var hint = document.getElementById("browser-vm-tabs-hint");
    var viewport = document.getElementById("browser-viewport");
    var urlInput = document.getElementById("browser-url");
    var statusText = document.getElementById("browser-status-text");

    if (!strip || !list || !viewport) return;

    var vm = DEFAULT_VM;
    var vmEnabled = false;
    var pollTimer = null;
    var conversationId = null;
    var tabs = [];
    var currentTabId = null;
    var ws = null;
    var vmPage = null;
    var canvas = null;
    var ctx = null;
    var stateEl = null;
    var timer = null;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function sessionToken() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
                return window.GBSecurity.getToken() || "";
            }
            if (window.GBSession && typeof window.GBSession.token === "function") {
                return window.GBSession.token() || "";
            }
        } catch (e) { /* shared session unavailable */ }
        return "";
    }

    function hasSession() {
        try {
            if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
                window.GBSession.isAuthenticated()) {
                return true;
            }
            return !!(sessionToken() || window.__GB_COOKIE_SESSION__);
        } catch (e) {
            return false;
        }
    }

    function authHeaders() {
        if (!hasSession()) return {};
        var security = window.GBSecurity;
        return security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders({}) : {};
    }

    function appParams() {
        return window.__gbAppParams__ || {};
    }

    function queryParam(name) {
        try { return new URLSearchParams(window.location.search).get(name) || ""; } catch (e) { return ""; }
    }

    function resolveConversation() {
        var p = appParams();
        conversationId = p.session_id || p.conversation_id || queryParam("session_id") || queryParam("conversation_id") || null;
        if (!conversationId && window.ChatState && window.ChatState.currentSessionId) {
            conversationId = window.ChatState.currentSessionId;
        }
    }

    function resolveVm() {
        var p = appParams();
        var explicit = p.vm || queryParam("vm");
        if (explicit) {
            vmEnabled = true;
            return Promise.resolve(String(explicit));
        }
        if (!hasSession()) return Promise.resolve(null);
        return fetch("/api/agent/vm/status", { headers: authHeaders() })
            .then(function (r) { return r.ok ? r.json() : null; })
            .then(function (data) {
                if (data && data.has_vm && data.vm_name) {
                    vmEnabled = true;
                    return String(data.vm_name);
                }
                return null;
            })
            .catch(function () { return null; });
    }

    function api(path, method, body) {
        if (!hasSession()) return Promise.resolve(null);
        var opts = { method: method || "GET", headers: authHeaders() };
        if (body) {
            opts.headers = Object.assign({ "Content-Type": "application/json" }, opts.headers);
            opts.body = JSON.stringify(body);
        }
        return fetch(path, opts).then(function (r) {
            if (!r.ok) throw new Error("HTTP " + r.status);
            return r.json();
        });
    }

    function tabPath(suffix) {
        return "/api/browser/vm/" + encodeURIComponent(vm) + "/tabs" + (suffix || "");
    }

    function browserAppActive() {
        var root = document.querySelector('.gb-app[data-gb-app="browser"]');
        return !!(root && root.isConnected && !document.hidden);
    }

    function loadTabs() {
        if (!vmEnabled || !browserAppActive()) return Promise.resolve(null);
        return api(tabPath()).then(function (data) {
            tabs = (data && data.tabs) || [];
            render();
            if (currentTabId && !tabs.some(function (t) { return t.id === currentTabId; })) {
                stopStream();
                currentTabId = null;
            }
        }).catch(function () {
            strip.style.display = "none";
        });
    }

    function render() {
        strip.style.display = "flex";
        list.textContent = "";
        tabs.forEach(function (tab) {
            var el = document.createElement("button");
            el.type = "button";
            el.className = "browser-vm-tab" + (tab.id === currentTabId ? " active" : "");
            el.setAttribute("data-tab-id", tab.id);
            if (tab.vm_controlled) el.setAttribute("data-vm-controlled", "true");
            el.title = (tab.title || tab.url || t("browser-vm-tab", "VM tab")) +
                (tab.vm_controlled ? " — " + t("browser-vm-controlled", "VM-controlled") : "");

            if (tab.vm_controlled) {
                var badge = document.createElement("span");
                badge.className = "browser-vm-badge";
                badge.textContent = t("browser-vm-badge", "VM");
                el.appendChild(badge);
            }

            var title = document.createElement("span");
            title.className = "browser-vm-tab-title";
            title.textContent = tab.title || tab.url || t("browser-new-tab", "New Tab");
            el.appendChild(title);

            if (tab.conversation_id && conversationId && tab.conversation_id !== conversationId) {
                var shared = document.createElement("span");
                shared.className = "browser-vm-shared";
                shared.textContent = t("browser-vm-shared", "shared");
                el.appendChild(shared);
            }

            el.addEventListener("click", function () { attachTab(tab); });

            var close = document.createElement("span");
            close.className = "browser-vm-tab-close";
            close.innerHTML = (window.GBIcons ? window.GBIcons.html("close", 13) : "");
            close.title = t("browser-vm-close", "Close VM tab");
            close.addEventListener("click", function (ev) {
                ev.stopPropagation();
                closeTab(tab.id);
            });
            el.appendChild(close);
            list.appendChild(el);
        });

        var open = document.createElement("button");
        open.type = "button";
        open.className = "browser-vm-tab-open";
        open.textContent = t("browser-vm-open", "+ VM tab");
        open.title = t("browser-vm-open-title", "Open a tab inside the agent VM");
        open.addEventListener("click", openTab);
        list.appendChild(open);

        if (hint) hint.textContent = vm === DEFAULT_VM ?
            t("browser-shared-across-conversations", "Shared across conversations") :
            t("browser-vm-name", "VM {vm}", { vm: vm });
    }

    function ensurePage() {
        if (vmPage && document.body.contains(vmPage)) return vmPage;
        vmPage = document.createElement("div");
        vmPage.className = "browser-page browser-vm-page";
        vmPage.id = "browser-vm-page";

        canvas = document.createElement("canvas");
        canvas.id = "browser-vm-canvas";
        canvas.addEventListener("click", function (ev) { clickAt(ev, false); });
        canvas.addEventListener("dblclick", function (ev) { clickAt(ev, true); });
        vmPage.appendChild(canvas);

        stateEl = document.createElement("div");
        stateEl.className = "browser-vm-state";
        stateEl.textContent = t("browser-vm-connecting", "Connecting to VM tab…");
        vmPage.appendChild(stateEl);

        viewport.appendChild(vmPage);
        ctx = canvas.getContext("2d");
        return vmPage;
    }

    function showPage(tab) {
        ensurePage();
        vmPage.classList.add("active");
        stateEl.textContent = t("browser-vm-connecting", "Connecting to VM tab…");
        if (urlInput) urlInput.value = tab.url || "";
        if (statusText) statusText.textContent = t("browser-vm-status", "VM tab: {title}",
            { title: tab.title || tab.url || t("browser-new-tab", "New Tab") });
    }

    function hidePage() {
        if (vmPage) vmPage.classList.remove("active");
    }

    function attachTab(tab) {
        currentTabId = tab.id;
        render();
        var body = { conversation_id: conversationId };
        api(tabPath("/" + encodeURIComponent(tab.id) + "/attach"), "POST", body)
            .catch(function () {   })
            .then(function () {
                showPage(tab);
                startStream(tab.id);
            });
    }

    function openTab() {
        api(tabPath(), "POST", {
            headless: true,
            vm: vm,
            conversation_id: conversationId,
            vm_controlled: true,
            title: t("browser-new-tab", "New Tab")
        }).then(function (data) {
            var tab = data && data.tab;
            return loadTabs().then(function () {
                if (tab) attachTab(tab);
            });
        }).catch(function () {
            if (statusText) statusText.textContent = t("browser-vm-open-failed", "Could not open a VM tab");
        });
    }

    function closeTab(id) {
        api(tabPath("/" + encodeURIComponent(id)), "DELETE")
            .catch(function () { return null; })
            .then(function () {
                if (currentTabId === id) {
                    stopStream();
                    currentTabId = null;
                    hidePage();
                }
                return loadTabs();
            });
    }

    function startStream(id) {
        stopStream();
        var proto = location.protocol === "https:" ? "wss:" : "ws:";
        ws = new WebSocket(proto + "//" + location.host + "/api/browser/session/" + encodeURIComponent(id) + "/stream");
        ws.binaryType = "arraybuffer";
        ws.onmessage = function (ev) {
            if (ev.data instanceof ArrayBuffer) renderFrame(ev.data);
        };
        ws.onopen = function () {
            if (stateEl) stateEl.textContent = "";
        };
        ws.onclose = function () {
            ws = null;
            if (currentTabId === id) {
                if (stateEl) stateEl.textContent = t("browser-vm-disconnected", "VM tab disconnected — reconnecting…");
                timer = setTimeout(function () { if (currentTabId === id) startStream(id); }, 2000);
            }
        };
        ws.onerror = function () { };
    }

    function stopStream() {
        if (timer) { clearTimeout(timer); timer = null; }
        if (ws) { ws.close(); ws = null; }
    }

    function renderFrame(data) {
        if (!ctx || !canvas) return;
        var blob = new Blob([data], { type: "image/png" });
        var url = URL.createObjectURL(blob);
        var img = new Image();
        img.onload = function () {
            canvas.width = img.width;
            canvas.height = img.height;
            ctx.drawImage(img, 0, 0);
            URL.revokeObjectURL(url);
            if (stateEl) stateEl.textContent = "";
        };
        img.onerror = function () { URL.revokeObjectURL(url); };
        img.src = url;
    }

    function clickAt(ev, doubleClick) {
        if (!currentTabId || !canvas || !canvas.width || !canvas.height) return;
        var rect = canvas.getBoundingClientRect();
        var scaleX = canvas.width / rect.width;
        var scaleY = canvas.height / rect.height;
        var x = Math.round((ev.clientX - rect.left) * scaleX);
        var y = Math.round((ev.clientY - rect.top) * scaleY);
        var body = { x: x, y: y };
        if (doubleClick) body.click_count = 2;
        api("/api/browser/session/" + encodeURIComponent(currentTabId) + "/click", "POST", body)
            .catch(function () {   });
    }

    function wrapLocalNavigation() {
        if (!window.GBBrowser) return;
        ["switchTab", "go", "addTab", "closeTab"].forEach(function (name) {
            var original = window.GBBrowser[name];
            if (typeof original !== "function" || original.__vmTabsWrapped) return;
            var wrapped = function () {
                hidePage();
                return original.apply(this, arguments);
            };
            wrapped.__vmTabsWrapped = true;
            window.GBBrowser[name] = wrapped;
        });
    }

    function wire() {
        resolveConversation();
        wrapLocalNavigation();

        var toolbar = document.querySelector(".browser-toolbar");
        if (toolbar) toolbar.addEventListener("click", hidePage);
        var localTabs = document.getElementById("browser-tabs-bar");
        if (localTabs) localTabs.addEventListener("click", hidePage);
        var input = document.getElementById("browser-url");
        if (input) input.addEventListener("focus", hidePage);

        resolveVm().then(function (name) {
            if (!name) {
                if (strip) strip.style.display = "none";
                return;
            }
            vm = name;
            if (!browserAppActive()) return;
            if (window.GBAppLifecycle) window.GBAppLifecycle.begin("browser");
            render();
            loadTabs();
            var poll = function () { loadTabs(); };
            if (window.GBAppLifecycle) {
                window.GBAppLifecycle.interval("browser", poll, POLL_MS);
            } else {
                pollTimer = setInterval(poll, POLL_MS);
            }
        });
    }

    document.addEventListener("gb-window-close", function (event) {
        var id = event && event.detail && event.detail.id;
        if (id === "browser" || (typeof id === "string" && id.indexOf("browser-") === 0)) stopPolling();
    });

    function stopPolling() {
        if (pollTimer) { clearInterval(pollTimer); pollTimer = null; }
        if (window.GBAppLifecycle) window.GBAppLifecycle.end("browser");
        vmEnabled = false;
        stopStream();
        if (strip) strip.style.display = "none";
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", wire);
    } else {
        wire();
    }

    window.GBVMTabs = {
        list: loadTabs,
        attach: function (id) {
            var tab = tabs.find(function (t) { return t.id === id; });
            if (tab) attachTab(tab);
        },
        open: openTab,
        close: closeTab,
        vm: function () { return vm; }
    };
})();
