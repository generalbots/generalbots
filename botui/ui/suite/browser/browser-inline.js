(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var winId = root.id ? root.id.replace("window-body-", "") : ("browser-" + Date.now());
    var API_BASE = "/api/browser";
    var registry = window.__GBBrowserRegistry || (window.__GBBrowserRegistry = {
        instances: {},
        active: null
    });
    var state = {
        pages: [],
        activePage: 0,
        loading: false,
        abort: null,
        contextLabel: null,
        contextDetail: ""
    };

    function q(id) {
        return root === document ? document.getElementById(id) : root.querySelector("#" + id);
    }

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function activePage() {
        return state.pages[state.activePage] || null;
    }

    function pageEl(index) {
        return root.querySelector('.browser-page[data-page="' + index + '"]');
    }

    var statusText = q("browser-status-text");
    var loadingIndicator = q("browser-loading-indicator");
    var pageInfo = q("browser-page-info");
    var securityInfo = q("browser-security-info");
    var protocolIcon = q("protocol-icon");
    var urlInput = q("browser-url");

    function browserMetrics() {
        var page = activePage() || {};
        var metrics = [{ label: "Tabs", value: state.pages.length, title: "Open browser tabs" }];
        var title = page.title || page.url || t("browser-new-tab", "New Tab");
        if (title) metrics.push({ label: "Page", value: title, title: page.url || title });
        return metrics;
    }

    function publishStatus(status, text, extra) {
        if (!window.GBStatus || typeof window.GBStatus.set !== "function") return;
        var payload = {
            state: status || "ready",
            text: text || t("status-ready", "Ready"),
            metrics: browserMetrics(),
            busy: status === "loading" || status === "busy",
            progress: status === "loading" ? { indeterminate: true, label: text || t("browser-loading", "Loading…") } : null
        };
        if (extra) Object.keys(extra).forEach(function (key) { payload[key] = extra[key]; });
        window.GBStatus.set("browser", payload);
    }

    function setBrowserStatus(text, status, extra) {
        if (!statusText) return;
        statusText.textContent = text;
        statusText.dataset.state = status || "ready";
        publishStatus(status || "ready", text, extra);
    }

    function setLoading(loading) {
        state.loading = !!loading;
        if (loadingIndicator) loadingIndicator.style.display = loading ? "inline" : "none";
        var button = q("btn-refresh");
        if (button) {
            button.classList.toggle("is-stop", loading);
            button.textContent = loading ? "\u25a0" : "\u21bb";
            button.setAttribute("aria-label", loading ? t("browser-stop", "Stop loading") : t("action-refresh", "Refresh"));
            button.setAttribute("title", loading ? t("browser-stop", "Stop loading") : t("action-refresh", "Refresh"));
        }
        var viewport = q("browser-viewport");
        if (viewport) viewport.setAttribute("aria-busy", loading ? "true" : "false");
        if (loading) setBrowserStatus(t("browser-loading", "Loading…"), "loading");
        else if (statusText && statusText.dataset.state === "loading") setBrowserStatus(t("status-ready", "Ready"), "ready");
    }

    function setSecurityInfo(url) {
        var connection = null;
        if (url && url.indexOf("https://") === 0) {
            if (protocolIcon) { protocolIcon.textContent = "\uD83D\uDD12"; protocolIcon.style.color = "var(--id-success)"; }
            if (securityInfo) { securityInfo.textContent = t("browser-secure", "Secure"); securityInfo.style.color = "var(--id-success)"; }
            connection = { state: "connected", text: t("browser-secure", "Secure"), title: "HTTPS connection" };
        } else if (url && url.indexOf("http://") === 0) {
            if (protocolIcon) { protocolIcon.textContent = "\u26A0\uFE0F"; protocolIcon.style.color = "var(--id-warn)"; }
            if (securityInfo) { securityInfo.textContent = t("browser-not-secure", "Not secure"); securityInfo.style.color = "var(--id-warn)"; }
            connection = { state: "warn", text: t("browser-not-secure", "Not secure"), title: "Plain HTTP connection" };
        } else {
            if (protocolIcon) { protocolIcon.textContent = "\uD83D\uDD10"; protocolIcon.style.color = "var(--id-muted)"; }
            if (securityInfo) securityInfo.textContent = "";
        }
        if (window.GBStatus && typeof window.GBStatus.set === "function") {
            window.GBStatus.set("browser", { connection: connection });
        }
    }

    function isUrl(str) {
        return /^(https?:\/\/|\/|localhost|\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})/i.test(str);
    }

    function sanitizeHtml(html) {
        var div = document.createElement("div");
        div.textContent = html == null ? "" : String(html);
        return div.innerHTML;
    }

    function createPageContent(index) {
        var host = q("browser-viewport");
        var page = document.createElement("div");
        page.className = "browser-page" + (index === state.activePage ? " active" : "");
        page.dataset.page = index;
        page.innerHTML = '<iframe class="browser-canvas" sandbox="allow-same-origin allow-scripts allow-forms allow-popups" src="about:blank" title="' +
            t("browser-page-frame", "Embedded page") + '"></iframe>';
        if (host) host.appendChild(page);
        return page;
    }

    function tabCloseLabel(index) {
        return t("browser-close-tab", "Close tab") + " " + (index + 1);
    }

    function focusTab(index) {
        var tab = root.querySelector('.browser-tab-select[data-select="' + index + '"]');
        if (tab) tab.focus();
    }

    function updateTabs() {
        var tabsBar = q("browser-tabs-bar");
        if (!tabsBar) return;
        var html = "";
        for (var i = 0; i < state.pages.length; i++) {
            var selected = i === state.activePage;
            var cls = selected ? " active" : "";
            var title = state.pages[i].title || t("browser-new-tab", "New Tab");
            var closeLabel = sanitizeHtml(tabCloseLabel(i));
            html += '<div class="browser-tab' + cls + '" data-idx="' + i + '">' +
                '<button type="button" class="browser-tab-select" role="tab" data-select="' + i +
                '" aria-selected="' + selected + '" tabindex="' + (selected ? 0 : -1) +
                '" title="' + sanitizeHtml(title) + '">' +
                '<span class="browser-tab-title">' + sanitizeHtml(title) + "</span></button>" +
                '<button type="button" class="browser-tab-close" data-close="' + i +
                '" aria-label="' + closeLabel + '" title="' + closeLabel + '">&times;</button></div>';
        }
        if (state.pages.length < 10) {
            html += '<button type="button" class="browser-tab-add" data-add="1" aria-label="' +
                sanitizeHtml(t("browser-new-tab", "New Tab")) + '">+</button>';
        }
        tabsBar.innerHTML = html;
    }

    function ensureIframe(host) {
        var iframe = host ? host.querySelector("iframe.browser-canvas") : null;
        if (!iframe && host) {
            iframe = document.createElement("iframe");
            iframe.className = "browser-canvas";
            iframe.setAttribute("sandbox", "allow-same-origin allow-scripts allow-forms allow-popups");
            iframe.src = "about:blank";
            iframe.title = t("browser-page-frame", "Embedded page");
            host.innerHTML = "";
            host.appendChild(iframe);
        }
        return iframe;
    }

    function notice(host, kind, message, targetUrl) {
        if (!host) return;
        var box = host.querySelector(".browser-embed-notice");
        if (!box) {
            box = document.createElement("div");
            box.className = "browser-embed-notice";
            box.setAttribute("role", "status");
            box.setAttribute("aria-live", "polite");
            host.appendChild(box);
        }
        box.dataset.kind = kind || "blocked";
        box.innerHTML = "";
        var title = document.createElement("strong");
        title.className = "browser-embed-notice-title";
        title.textContent = kind === "empty" ? t("browser-embed-empty-title", "Nothing to display") :
            t("browser-embed-blocked-title", "This page cannot be shown inside the Browser");
        var body = document.createElement("p");
        body.className = "browser-embed-notice-body";
        body.textContent = message || t("browser-embed-blocked-body", "The site refused to be embedded. Loading has stopped; nothing opened automatically.");
        box.appendChild(title);
        box.appendChild(body);
        if (targetUrl) {
            var open = document.createElement("button");
            open.type = "button";
            open.className = "browser-embed-open";
            open.textContent = t("browser-open-external", "Open in a new tab");
            open.addEventListener("click", function () {
                window.open(targetUrl, "_blank", "noopener,noreferrer");
            });
            box.appendChild(open);
        }
    }

    function clearNotice(host) {
        var box = host ? host.querySelector(".browser-embed-notice") : null;
        if (box) box.remove();
    }

    function syncHistory() {
        var page = activePage();
        if (!page) return;
        page.historyIndex = page.historyIndex;
        var back = q("btn-back");
        var forward = q("btn-forward");
        if (back) back.disabled = page.historyIndex <= 0;
        if (forward) forward.disabled = page.historyIndex >= page.history.length - 1;
    }

    function resolveAccessToken() {
        if (window.getGBAccessToken) {
            var readable = window.getGBAccessToken();
            if (readable) return readable;
        }
        return "";
    }

    function authHeaders() {
        var token = resolveAccessToken();
        return token ? { Authorization: "Bearer " + token } : {};
    }

    function navigateSameOrigin(url) {
        var host = pageEl(state.activePage);
        var iframe = ensureIframe(host);
        if (!iframe) return false;
        clearNotice(host);
        setLoading(true);
        iframe.onload = function () {
            iframe.onload = null;
            setLoading(false);
            setBrowserStatus(t("browser-done", "Done"), "ready");
        };
        iframe.onerror = function () {
            iframe.onerror = null;
            showEmbedFailure(host, "blocked", t("browser-embed-failed", "The page did not load."), url);
        };
        iframe.removeAttribute("srcdoc");
        iframe.src = url;
        var page = activePage();
        if (page) {
            page.title = url.split("/").pop() || t("browser-project-preview", "Project preview");
            page.url = url;
        }
        updateTabs();
        if (pageInfo) pageInfo.textContent = activePage().title;
        return true;
    }

    async function navigateTo(url, skipHistory) {
        if (!url) return;
        if (!isUrl(url)) url = "https://www.google.com/search?q=" + encodeURIComponent(url);
        var page = activePage();
        if (!page) return;
        if (!skipHistory) {
            page.history = page.history.slice(0, (page.historyIndex || 0) + 1);
            page.history.push(url);
            page.historyIndex = page.history.length - 1;
        }
        page.url = url;
        syncHistory();
        try {
            var target = new URL(url, window.location.href);
            var sameOrigin = target.origin === window.location.origin;
            var isSuite = sameOrigin && target.pathname.indexOf("/suite/") === 0;
            var isWorkspace = sameOrigin && /^\/api\/vibe\/projects\/[^\/]+\/serve\//.test(target.pathname);
            var isPreview = sameOrigin && /^\/api\/vibe\/projects\/[^\/]+\/vm-preview/.test(target.pathname);
            if (isSuite || isWorkspace || isPreview) {
                navigateSameOrigin(target.href);
                return;
            }
            await fetchViaProxy(url);
        } catch (error) {
            failNavigation(error);
        }
    }

    function failNavigation(error) {
        var host = pageEl(state.activePage);
        var message = error && error.message ? error.message : t("browser-embed-failed", "The page did not load.");
        showEmbedFailure(host, "blocked", message, activePage() ? activePage().url : "");
        state.contextLabel = t("browser-error-embedding", "Embedding restriction");
        state.contextDetail = "category: blocked";
    }

    function showEmbedFailure(host, kind, message, url) {
        if (!host) return;
        var iframe = ensureIframe(host);
        if (iframe) iframe.removeAttribute("src");
        notice(host, kind, message, url);
        setLoading(false);
        setBrowserStatus(kind === "blocked" ? t("browser-load-blocked", "Page blocked") : t("browser-load-failed", "Page unavailable"), "error");
        if (pageInfo) pageInfo.textContent = t("browser-embed-stopped", "Loading stopped");
    }

    async function fetchViaProxy(url) {
        var host = pageEl(state.activePage);
        var requestPage = state.activePage;
        if (state.abort) state.abort.abort();
        state.abort = typeof AbortController === "function" ? new AbortController() : null;
        try {
            setLoading(true);
            setSecurityInfo(url);
            if (urlInput) urlInput.value = url;
            clearNotice(host);
            var resp = await fetch(API_BASE + "/proxy?url=" + encodeURIComponent(url), {
                headers: authHeaders(),
                signal: state.abort ? state.abort.signal : undefined
            });
            if (!resp.ok) {
                throw new Error(resp.status === 401 ? t("browser-auth-required", "Sign in to load this page") : t("browser-http-error", "The page returned an error") + " (" + resp.status + ")");
            }
            var data = await resp.json();
            if (state.activePage !== requestPage) return;
            var page = activePage();
            var targetHost = pageEl(requestPage);
            var iframe = ensureIframe(targetHost);
            var content = data.content || data.html || "";
            if (!content.trim()) {
                showEmbedFailure(targetHost, "empty", t("browser-embed-empty-body", "The page returned no content."), url);
                return;
            }
            if (iframe) iframe.srcdoc = content;
            if (page) {
                page.title = data.title || url;
                page.url = url;
            }
            updateTabs();
            if (pageInfo) pageInfo.textContent = data.title || url;
            setBrowserStatus(t("browser-done", "Done"), "ready");
            state.contextLabel = t("browser-loaded-page", "Loaded page");
            state.contextDetail = "";
        } catch (error) {
            if (error && error.name === "AbortError") {
                setLoading(false);
                setBrowserStatus(t("browser-stopped", "Loading stopped"), "ready");
                return;
            }
            showEmbedFailure(host, "blocked", error && error.message, url);
            state.contextLabel = t("browser-error-embedding", "Embedding restriction");
            state.contextDetail = "category: blocked";
        } finally {
            state.abort = null;
            setLoading(false);
        }
    }

    function goBack() {
        var page = activePage();
        if (!page || page.historyIndex <= 0) return;
        page.historyIndex -= 1;
        navigateTo(page.history[page.historyIndex], true);
        syncHistory();
    }

    function goForward() {
        var page = activePage();
        if (!page || page.historyIndex >= page.history.length - 1) return;
        page.historyIndex += 1;
        navigateTo(page.history[page.historyIndex], true);
        syncHistory();
    }

    function reload() {
        if (state.loading) {
            stop();
            return;
        }
        var page = activePage();
        if (!page || !page.url) return;
        navigateTo(page.url);
    }

    function stop() {
        if (state.abort) {
            try { state.abort.abort(); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.stop"); }
        }
        setLoading(false);
        setBrowserStatus(t("browser-stopped", "Loading stopped"), "ready");
    }

    function goHome() {
        var page = activePage();
        var host = pageEl(state.activePage);
        var iframe = ensureIframe(host);
        if (iframe) { iframe.removeAttribute("srcdoc"); iframe.src = "about:blank"; }
        clearNotice(host);
        if (page) { page.url = ""; page.title = t("browser-new-tab", "New Tab"); page.historyIndex = -1; }
        if (urlInput) urlInput.value = "";
        setSecurityInfo("");
        updateTabs();
        setLoading(false);
        setBrowserStatus(t("status-ready", "Ready"), "ready");
    }

    var api = {
        go: navigateTo,
        stop: stop,
        back: goBack,
        forward: goForward,
        reload: reload,
        navigateSearch: function () {
            var input = q("browser-search");
            var value = input ? input.value.trim() : "";
            if (value) navigateTo(value);
        },
        addTab: function () {
            if (state.pages.length >= 10) return;
            var index = state.pages.length;
            var host = createPageContent(index);
            state.pages.push({ title: t("browser-new-tab", "New Tab"), url: "", pageEl: host, history: [], historyIndex: -1 });
            api.switchTab(index, { focus: true });
        },
        closeTab: function (index) {
            if (state.pages.length <= 1) return;
            if (index < 0 || index >= state.pages.length) return;
            var page = state.pages[index];
            if (page && page.pageEl) page.pageEl.remove();
            state.pages.splice(index, 1);
            // Closing a background tab must not select the next tab in its
            // place; only the active index shifts when the tab was before it.
            if (index < state.activePage) state.activePage -= 1;
            if (state.activePage >= state.pages.length) state.activePage = state.pages.length - 1;
            if (state.activePage < 0) state.activePage = 0;
            state.pages.forEach(function (item, i) {
                if (item.pageEl) item.pageEl.dataset.page = i;
            });
            api.switchTab(state.activePage);
            // Focus follows the tab nearest the closed position, never the
            // removed close control and never the new-tab action while a tab
            // survives.
            focusTab(Math.min(index, state.pages.length - 1));
        },
        switchTab: function (index, options) {
            if (index < 0 || index >= state.pages.length) return;
            var current = pageEl(state.activePage);
            if (current) current.classList.remove("active");
            state.activePage = index;
            var host = pageEl(index);
            if (host) host.classList.add("active");
            var page = activePage();
            if (page) {
                if (urlInput) urlInput.value = page.url || "";
                setSecurityInfo(page.url);
                state.contextLabel = t("browser-navigation", "Browser navigation");
            }
            syncHistory();
            updateTabs();
            if (options && options.focus) focusTab(index);
        },
        screenshot: function () {
            if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) {
                setBrowserStatus(t("browser-screenshot-unsupported", "Screenshots are not supported here"), "warn");
                return;
            }
            navigator.mediaDevices.getDisplayMedia({ video: true }).then(function (stream) {
                var track = stream.getVideoTracks()[0];
                var video = document.createElement("video");
                video.srcObject = stream;
                video.play();
                video.onloadedmetadata = function () {
                    var canvas = document.createElement("canvas");
                    canvas.width = video.videoWidth;
                    canvas.height = video.videoHeight;
                    canvas.getContext("2d").drawImage(video, 0, 0);
                    track.stop();
                    var link = document.createElement("a");
                    link.href = canvas.toDataURL("image/png");
                    link.download = "gb-browser-screenshot-" + Date.now() + ".png";
                    link.click();
                    setBrowserStatus(t("browser-screenshot-saved", "Screenshot saved"), "success");
                };
            }).catch(function () {
                setBrowserStatus(t("browser-screenshot-cancelled", "Screenshot cancelled"), "warn");
            });
        },
        bookmark: function () {
            var url = urlInput ? (urlInput.value || "").trim() : "";
            if (!url) {
                setBrowserStatus(t("browser-nothing-to-bookmark", "Nothing to bookmark"), "warn");
                return;
            }
            var key = "gb-browser-bookmarks";
            var list = [];
            try { list = JSON.parse(window.localStorage.getItem(key) || "[]"); } catch (error) { list = []; }
            if (list.indexOf(url) === -1) list.push(url);
            try { window.localStorage.setItem(key, JSON.stringify(list)); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.bookmark"); }
            setBrowserStatus(t("browser-bookmarked", "Bookmarked") + " " + url, "success");
        },
        root: root,
        setActive: function () { registry.active = api; }
    };

    if (registry.instances[winId] && registry.instances[winId] !== api) {
        registry.instances[winId].dispose();
    }
    registry.instances[winId] = api;
    registry.active = api;
    if (!window.GBBrowser || !window.GBBrowser.__dispatcher) {
        window.GBBrowser = {
            __dispatcher: true,
            resolve: function () { return registry.active || api; }
        };
        ["go", "stop", "back", "forward", "reload", "navigateSearch", "addTab", "closeTab", "switchTab", "screenshot", "bookmark", "setActive"].forEach(function (name) {
            window.GBBrowser[name] = function () {
                var target = window.GBBrowser.resolve();
                return target[name].apply(target, arguments);
            };
        });
    }

    function onRootActivate() { registry.active = api; }
    root.addEventListener("pointerdown", onRootActivate, true);
    root.addEventListener("focusin", onRootActivate, true);

    var tabsBar = q("browser-tabs-bar");
    if (tabsBar) {
        tabsBar.addEventListener("click", function (event) {
            var close = event.target.closest("[data-close]");
            if (close) {
                event.preventDefault();
                event.stopPropagation();
                api.closeTab(parseInt(close.getAttribute("data-close"), 10));
                return;
            }
            var add = event.target.closest("[data-add]");
            if (add) { api.addTab(); return; }
            var select = event.target.closest(".browser-tab-select");
            if (select) api.switchTab(parseInt(select.getAttribute("data-select"), 10), { focus: true });
        });
        tabsBar.addEventListener("keydown", function (event) {
            var select = event.target.closest(".browser-tab-select");
            if (!select) return;
            var index = parseInt(select.getAttribute("data-select"), 10);
            var next = null;
            if (event.key === "ArrowRight") next = Math.min(state.pages.length - 1, index + 1);
            else if (event.key === "ArrowLeft") next = Math.max(0, index - 1);
            else if (event.key === "Home") next = 0;
            else if (event.key === "End") next = state.pages.length - 1;
            if (next === null) return;
            event.preventDefault();
            api.switchTab(next, { focus: true });
        });
    }

    if (urlInput) {
        urlInput.addEventListener("keydown", function (event) {
            if (event.key === "Enter") {
                event.preventDefault();
                navigateTo(urlInput.value.trim());
            }
        });
    }
    var go = q("btn-go");
    if (go) go.addEventListener("click", function () { navigateTo(urlInput ? urlInput.value.trim() : ""); });
    var back = q("btn-back");
    if (back) back.addEventListener("click", goBack);
    var forward = q("btn-forward");
    if (forward) forward.addEventListener("click", goForward);
    var refresh = q("btn-refresh");
    if (refresh) refresh.addEventListener("click", reload);
    var home = q("btn-home");
    if (home) home.addEventListener("click", goHome);
    var screenshot = q("btn-screenshot");
    if (screenshot) screenshot.addEventListener("click", function () { api.screenshot(); });
    var bookmark = q("btn-bookmark");
    if (bookmark) bookmark.addEventListener("click", function () { api.bookmark(); });

    ["btn-back", "btn-forward", "btn-refresh", "btn-home", "btn-go"].forEach(function (id) {
        var button = q(id);
        if (!button) return;
        button.addEventListener("focus", function () {
            state.contextLabel = t("browser-navigation", "Browser navigation");
            state.contextDetail = "control: " + (button.getAttribute("aria-label") || id);
        });
    });

    state.pages.push({ title: t("browser-new-tab", "New Tab"), url: "", pageEl: pageEl(0), history: [], historyIndex: -1 });
    updateTabs();
    setBrowserStatus(t("status-ready", "Ready"), "ready");

    if (window.GBStatus && typeof window.GBStatus.registerHelp === "function") {
        [
            ["btn-back", t("browser-help-back", "Go back in this window")],
            ["btn-forward", t("browser-help-forward", "Go forward in this window")],
            ["btn-refresh", t("browser-help-reload", "Reload or stop the current page")],
            ["btn-home", t("browser-help-home", "Return to the start page")],
            ["browser-url", t("browser-help-url", "Enter a URL or search the web")],
            ["btn-go", t("browser-help-go", "Open the address in this window")]
        ].forEach(function (item) {
            var element = q(item[0]);
            if (element) window.GBStatus.registerHelp(element, item[1]);
        });
    }

    function mountChat() {
        if (!window.GBEntityChat || !window.GBEntityChat.attach) return;
        var host = q("browser-chat-mount");
        if (!host || host.__gbChatBound) return;
        host.__gbChatBound = true;
        host.innerHTML = "";
        var wrap = document.createElement("div");
        wrap.className = "browser-chat-inline";
        var actions = document.createElement("div");
        actions.className = "browser-chat-actions";
        var controls = document.createElement("button");
        controls.type = "button";
        controls.textContent = t("browser-chat-controls", "Explain these navigation controls");
        var error = document.createElement("button");
        error.type = "button";
        error.textContent = t("browser-chat-error", "Explain this error");
        actions.appendChild(controls);
        actions.appendChild(error);
        var target = document.createElement("div");
        wrap.appendChild(actions);
        wrap.appendChild(target);
        host.appendChild(wrap);
        var config = {
            id: "browser-" + winId,
            entity: { type: "app", id: "browser-ui", name: "Browser navigation" },
            question: t("browser-chat-controls-q", "Explain the Back, Forward and Reload controls and their keyboard shortcuts."),
            recheck: function () { return { allowed: true }; }
        };
        Object.defineProperty(config, "context", {
            get: function () {
                var label = state.contextLabel || t("browser-navigation", "Browser navigation");
                return label + (state.contextDetail ? " · " + state.contextDetail : "");
            }
        });
        var handle = window.GBEntityChat.attach(target, config);
        state.chatHandle = handle;
        function setQuestion(text) {
            if (handle && handle.update) handle.update({ question: text, context: "control" });
            var input = target.querySelector(".gb-entity-question");
            if (input) input.focus();
        }
        controls.addEventListener("click", function () {
            setQuestion(t("browser-chat-controls-q", "Explain the Back, Forward and Reload controls and their keyboard shortcuts."));
        });
        error.addEventListener("click", function () {
            setQuestion(t("browser-chat-error-q", "Explain this embedding error and what I can do next, without sending the address or page text."));
        });
    }

    function deepLinkUrl() {
        var params = window.__gbAppParams__ || {};
        if (params.url) return String(params.url);
        try { return new URLSearchParams(window.location.search).get("url") || ""; } catch (error) { return ""; }
    }

    document.addEventListener("gb:deep-link", function (event) {
        var detail = event.detail || {};
        if (detail.appId !== "browser" || !detail.params || !detail.params.url) return;
        if (registry.active !== api) return;
        navigateTo(String(detail.params.url));
    });

    api.dispose = function () {
        root.removeEventListener("pointerdown", onRootActivate, true);
        root.removeEventListener("focusin", onRootActivate, true);
        if (registry.instances[winId] === api) delete registry.instances[winId];
    };

    var startUrl = deepLinkUrl();
    if (startUrl) navigateTo(startUrl);
    mountChat();
})();
