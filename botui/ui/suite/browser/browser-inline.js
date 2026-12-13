(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var winId = root.id ? root.id.replace("window-body-", "") : ("browser-" + Date.now());
    var API_BASE = "/api/browser";
    var MAX_TABS = 10;
    var LOAD_TIMEOUT_MS = 20000;
    var registry = window.__GBBrowserRegistry || (window.__GBBrowserRegistry = {
        instances: {},
        active: null
    });
    var state = {
        pages: [],
        activePage: 0,
        contextLabel: null,
        contextDetail: "",
        contextKind: "view",
        contextControl: null,
        contextEmbedKind: null,
        assistHandle: null,
        disposers: []
    };
    var tabs = null;

    function q(id) {
        return root === document ? document.getElementById(id) : root.querySelector("#" + id);
    }

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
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
        var page = activePage();
        if (page) {
            page.statusText = text;
            page.statusState = status || "ready";
        }
        if (!statusText) return;
        statusText.textContent = text;
        statusText.dataset.state = status || "ready";
        publishStatus(status || "ready", text, extra);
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

    function titleFromUrl(url) {
        try {
            var a = document.createElement("a");
            a.href = url;
            var tail = (a.pathname || "").split("/").filter(Boolean).pop();
            return tail || a.hostname || t("browser-project-preview", "Project preview");
        } catch (error) {
            return t("browser-project-preview", "Project preview");
        }
    }

    function createPageContent(index) {
        var host = q("browser-viewport");
        var page = document.createElement("div");
        page.className = "browser-page" + (index === state.activePage ? " active" : "");
        page.dataset.page = index;
        page.innerHTML = '<iframe class="browser-canvas" sandbox="allow-same-origin allow-scripts allow-forms allow-popups" src="about:blank" title="' +
            sanitizeHtml(t("browser-page-frame", "Embedded page")) + '"></iframe>';
        if (host) host.appendChild(page);
        return page;
    }

    function updateTabs() {
        if (tabs) tabs.updateTabs();
    }

    function focusTab(index) {
        if (tabs) tabs.focusTab(index);
    }

    function syncLoading() {
        var page = activePage();
        var loading = !!(page && page.loading);
        if (loadingIndicator) loadingIndicator.style.display = loading ? "inline" : "none";
        var button = q("btn-refresh");
        if (button) {
            var icon = button.querySelector(".browser-nav-icon");
            var label = button.querySelector(".browser-nav-text");
            if (icon) icon.textContent = loading ? "\u25a0" : "\u21bb";
            if (label) label.textContent = loading ? t("browser-stop", "Stop loading") : t("action-refresh", "Refresh");
            button.classList.toggle("is-stop", loading);
            button.setAttribute("aria-label", loading ? t("browser-stop", "Stop loading") : t("action-refresh", "Refresh"));
            button.setAttribute("title", loading ? t("browser-stop", "Stop loading") : t("action-refresh", "Refresh"));
        }
        var viewport = q("browser-viewport");
        if (viewport) viewport.setAttribute("aria-busy", loading ? "true" : "false");
        if (!statusText) return;
        if (loading) {
            statusText.textContent = t("browser-loading", "Loading…");
            statusText.dataset.state = "loading";
            publishStatus("loading", statusText.textContent);
        } else {
            var text = (page && page.statusText) || t("status-ready", "Ready");
            var status = (page && page.statusState) || "ready";
            statusText.textContent = text;
            statusText.dataset.state = status;
            publishStatus(status, text);
        }
    }

    function setPageLoading(page, loading) {
        if (!page) return;
        page.loading = !!loading;
        if (page === activePage()) syncLoading();
    }

    function setPageStatus(page, text, status) {
        if (!page) return;
        page.statusText = text;
        page.statusState = status || "ready";
        if (page === activePage() && statusText) {
            statusText.textContent = text;
            statusText.dataset.state = status || "ready";
            publishStatus(status || "ready", text);
        }
    }

    function setPageInfo(page, text) {
        if (!page) return;
        page.info = text || "";
        if (page === activePage() && pageInfo) pageInfo.textContent = page.info;
    }

    function renderActivePage(page) {
        if (!page) return;
        if (urlInput) urlInput.value = page.url || "";
        setSecurityInfo(page.url);
        if (pageInfo) pageInfo.textContent = page.info || page.title || "";
        if (statusText) {
            statusText.textContent = page.statusText || t("status-ready", "Ready");
            statusText.dataset.state = page.statusState || "ready";
        }
        publishStatus(page.statusState || "ready", page.statusText || t("status-ready", "Ready"));
        syncLoading();
        if (page.embedKind) setErrorContext(page.embedKind);
        else defaultContext();
    }

    function errorCategory(kind) {
        var key = "browser-error-" + (kind || "unavailable");
        return t(key, kind || "unavailable");
    }

    function errorStatus(kind) {
        if (kind === "blocked") return t("browser-load-blocked", "Page blocked");
        if (kind === "restricted") return t("browser-load-restricted", "Sign-in required");
        if (kind === "empty") return t("browser-load-empty", "Nothing to display");
        if (kind === "unsupported") return t("browser-load-unsupported", "Cannot show this file");
        return t("browser-load-failed", "Page unavailable");
    }

    function errorTitle(kind) {
        if (kind === "empty") return t("browser-embed-empty-title", "Nothing to display");
        if (kind === "restricted") return t("browser-embed-restricted-title", "Sign in to show this page");
        if (kind === "unavailable") return t("browser-embed-unavailable-title", "This page is unavailable");
        if (kind === "unsupported") return t("browser-embed-unsupported-title", "This file cannot be shown here");
        return t("browser-embed-blocked-title", "This page cannot be shown inside the Browser");
    }

    function errorBody(kind) {
        if (kind === "empty") return t("browser-embed-empty-body", "The page returned no content.");
        if (kind === "restricted") return t("browser-embed-restricted-body", "This page needs a signed-in session. Nothing opened automatically.");
        if (kind === "unavailable") return t("browser-embed-unavailable-body", "The page could not be loaded. Nothing opened automatically.");
        if (kind === "unsupported") return t("browser-embed-unsupported-body", "The Browser shows web pages. Open this file in a new tab to use its own viewer.");
        return t("browser-embed-blocked-body", "The site refused to be embedded. Loading has stopped; nothing opened automatically.");
    }

    function setContext(label, detail, kind, controlId, embedKind) {
        state.contextLabel = label || t("browser-navigation", "Browser navigation");
        state.contextDetail = detail || "";
        state.contextKind = kind || "view";
        state.contextControl = controlId || null;
        state.contextEmbedKind = embedKind || null;
        if (state.assistHandle && typeof state.assistHandle.setContext === "function") {
            state.assistHandle.setContext(state.contextLabel);
        }
    }

    function defaultContext() {
        setContext(t("browser-navigation", "Browser navigation"), "view: browser", "view");
    }

    function setErrorContext(kind) {
        setContext(t("browser-error-context", "Error: {category}", { category: errorCategory(kind) }),
            "category: " + (kind || "unavailable"), "error", null, kind || "unavailable");
    }

    function externalOpenAllowed(url) {
        return !!url && /^https?:\/\//i.test(url) && typeof window.open === "function";
    }

    function notice(host, kind, message, targetUrl, page) {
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
        box.textContent = "";
        var title = document.createElement("strong");
        title.className = "browser-embed-notice-title";
        title.textContent = errorTitle(kind);
        var body = document.createElement("p");
        body.className = "browser-embed-notice-body";
        body.textContent = errorBody(kind);
        box.appendChild(title);
        box.appendChild(body);
        if (message) {
            var detail = document.createElement("p");
            detail.className = "browser-embed-notice-detail";
            detail.textContent = message;
            box.appendChild(detail);
        }
        var guidance = document.createElement("p");
        guidance.className = "browser-embed-guidance";
        guidance.textContent = t("browser-embed-guidance", "Choose an action below. Nothing opens unless you choose it.");
        box.appendChild(guidance);
        var actions = document.createElement("div");
        actions.className = "browser-embed-actions";
        function addAction(label, className, handler) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = className;
            button.textContent = label;
            button.addEventListener("click", handler);
            actions.appendChild(button);
        }
        if (kind !== "empty" && kind !== "unsupported" && page && page.url) {
            addAction(t("browser-retry", "Try again"), "browser-embed-secondary", function () {
                navigateTo(page.url, true, page);
            });
        }
        if (externalOpenAllowed(targetUrl)) {
            addAction(t("browser-open-external", "Open in a new tab"), "browser-embed-open", function () {
                window.open(targetUrl, "_blank", "noopener,noreferrer");
            });
        }
        if (api.__hasAssist) {
            addAction(t("browser-embed-ask", "Explain this"), "browser-embed-secondary", function () {
                setErrorContext(kind);
                api.openAssist();
            });
        }
        addAction(t("browser-embed-dismiss", "Dismiss"), "browser-embed-secondary", function () {
            clearNotice(host);
            var active = activePage();
            if (active) {
                setPageStatus(active, active.statusText || t("status-ready", "Ready"), active.statusState || "ready");
            }
        });
        box.appendChild(actions);
        if (page === activePage()) {
            box.setAttribute("tabindex", "-1");
            try { box.focus({ preventScroll: true }); } catch (error) { void error; }
        }
    }

    function clearNotice(host) {
        var box = host ? host.querySelector(".browser-embed-notice") : null;
        if (box) box.remove();
    }

    function showEmbedFailure(host, kind, message, url, page) {
        if (!host) return;
        page = page || activePage();
        var iframe = ensureIframe(host);
        if (iframe) { iframe.removeAttribute("srcdoc"); iframe.removeAttribute("src"); }
        page.embedKind = kind || "unavailable";
        page.info = t("browser-embed-stopped", "Loading stopped");
        setPageLoading(page, false);
        setPageStatus(page, errorStatus(kind), kind === "empty" ? "warn" : "error");
        setPageInfo(page, page.info);
        setErrorContext(page.embedKind);
        notice(host, page.embedKind, message, url, page);
    }

    function syncHistory() {
        var page = activePage();
        if (!page) return;
        var back = q("btn-back");
        var forward = q("btn-forward");
        if (back) back.disabled = (page.historyIndex || -1) <= 0;
        if (forward) forward.disabled = (page.historyIndex || -1) >= page.history.length - 1;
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

    function ensureIframe(host) {
        var iframe = host ? host.querySelector("iframe.browser-canvas") : null;
        if (!iframe && host) {
            iframe = document.createElement("iframe");
            iframe.className = "browser-canvas";
            iframe.setAttribute("sandbox", "allow-same-origin allow-scripts allow-forms allow-popups");
            iframe.src = "about:blank";
            iframe.title = t("browser-page-frame", "Embedded page");
            host.textContent = "";
            host.appendChild(iframe);
        }
        return iframe;
    }

    function cancelPage(page) {
        if (!page) return;
        page.loadToken = (page.loadToken || 0) + 1;
        if (page.timer) { clearTimeout(page.timer); page.timer = null; }
        if (page.abort) {
            try { page.abort.abort(); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.cancel"); }
            page.abort = null;
        }
    }

    function navigateSameOrigin(url, page) {
        var index = state.pages.indexOf(page);
        var host = pageEl(index);
        var iframe = ensureIframe(host);
        if (!host || !iframe) return false;
        clearNotice(host);
        cancelPage(page);
        var token = page.loadToken;
        page.url = url;
        page.title = titleFromUrl(url);
        page.info = t("browser-loading", "Loading…");
        setPageLoading(page, true);
        setPageInfo(page, page.info);
        updateTabs();
        if (page === activePage()) {
            if (urlInput) urlInput.value = url;
            setSecurityInfo(url);
        }
        iframe.onload = function () {
            if (page.loadToken !== token) return;
            iframe.onload = null;
            iframe.onerror = null;
            if (page.timer) { clearTimeout(page.timer); page.timer = null; }
            try {
                var docTitle = iframe.contentDocument && iframe.contentDocument.title;
                if (docTitle && docTitle.trim()) page.title = docTitle.trim();
            } catch (error) { void error; }
            page.embedKind = null;
            setPageLoading(page, false);
            setPageStatus(page, t("browser-done", "Done"), "ready");
            setPageInfo(page, page.title);
            updateTabs();
        };
        iframe.onerror = function () {
            if (page.loadToken !== token) return;
            showEmbedFailure(host, "unavailable", t("browser-embed-failed", "The page did not load."), url, page);
        };
        page.timer = setTimeout(function () {
            if (page.loadToken !== token) return;
            showEmbedFailure(host, "unavailable", t("browser-load-timeout", "The page did not respond. Loading has stopped."), url, page);
        }, LOAD_TIMEOUT_MS);
        iframe.removeAttribute("srcdoc");
        iframe.src = url;
        return true;
    }

    async function navigateTo(url, skipHistory, targetPage) {
        url = String(url || "").trim();
        var page = targetPage || activePage();
        if (!page) return;
        if (!url) {
            if (page === activePage()) setBrowserStatus(t("browser-nothing-to-load", "Enter an address to open."), "warn");
            return;
        }
        if (!isUrl(url)) url = "https://www.google.com/search?q=" + encodeURIComponent(url);
        if (!skipHistory) {
            page.history = page.history.slice(0, (page.historyIndex || -1) + 1);
            page.history.push(url);
            page.historyIndex = page.history.length - 1;
        }
        page.url = url;
        if (page === activePage()) {
            syncHistory();
            if (urlInput) urlInput.value = url;
        }
        try {
            var target = new URL(url, window.location.href);
            var sameOrigin = target.origin === window.location.origin;
            var isSuite = sameOrigin && target.pathname.indexOf("/suite/") === 0;
            var isWorkspace = sameOrigin && /^\/api\/vibe\/projects\/[^\/]+\/serve\//.test(target.pathname);
            var isPreview = sameOrigin && /^\/api\/vibe\/projects\/[^\/]+\/vm-preview/.test(target.pathname);
            if (isSuite || isWorkspace || isPreview) {
                navigateSameOrigin(target.href, page);
                return;
            }
            await fetchViaProxy(url, page);
        } catch (error) {
            failNavigation(error, page);
        }
    }

    function failNavigation(error, page) {
        page = page || activePage();
        var host = pageEl(state.pages.indexOf(page));
        var message = error && error.message ? error.message : t("browser-embed-failed", "The page did not load.");
        showEmbedFailure(host, "blocked", message, page ? page.url : "", page);
    }

    function proxyErrorKind(status) {
        if (status === 401 || status === 403) return "restricted";
        if (status === 400) return "blocked";
        return "unavailable";
    }

    function embedKindFor(contentType) {
        var ct = String(contentType || "").toLowerCase();
        if (ct.indexOf("html") !== -1) return "html";
        if (/^text\//.test(ct) || ct.indexOf("json") !== -1 || ct.indexOf("xml") !== -1) return "text";
        return "unsupported";
    }

    function plainTextDocument(content) {
        return '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">' +
            '<style>html,body{margin:0}body{padding:16px;color:#1f2328;background:#fff;font:14px/1.5 system-ui,sans-serif}' +
            'pre{margin:0;white-space:pre-wrap;overflow-wrap:anywhere;font:inherit}</style><pre>' +
            sanitizeHtml(content) + "</pre>";
    }

    async function readErrorDetail(response) {
        try {
            var data = await response.json();
            if (data && typeof data.message === "string") return data.message;
        } catch (error) {
            void error;
        }
        return "";
    }

    async function fetchViaProxy(url, page) {
        var host = pageEl(state.pages.indexOf(page));
        if (!host) return;
        cancelPage(page);
        var token = page.loadToken;
        var controller = typeof AbortController === "function" ? new AbortController() : null;
        page.abort = controller;
        clearNotice(host);
        setPageLoading(page, true);
        setPageInfo(page, t("browser-loading", "Loading…"));
        if (page === activePage()) {
            setSecurityInfo(url);
            if (urlInput) urlInput.value = url;
        }
        try {
            var response = await fetch(API_BASE + "/proxy?url=" + encodeURIComponent(url), {
                headers: authHeaders(),
                signal: controller ? controller.signal : undefined
            });
            if (page.loadToken !== token) return;
            if (!response.ok) {
                var detail = await readErrorDetail(response);
                var kind = proxyErrorKind(response.status);
                var message = kind === "restricted" ? t("browser-auth-required", "Sign in to load this page") :
                    t("browser-http-error", "The page returned an error") + " (" + response.status + ")" +
                    (detail ? " · " + detail : "");
                showEmbedFailure(host, kind, message, url, page);
                return;
            }
            var data = await response.json();
            if (page.loadToken !== token) return;
            if (state.pages.indexOf(page) === -1) return;
            var targetStatus = Number(data.status || 0);
            if (targetStatus >= 400) {
                showEmbedFailure(host, "unavailable",
                    t("browser-http-status", "The page returned HTTP {status}.", { status: targetStatus }), url, page);
                return;
            }
            var content = String(data.content == null ? "" : data.content);
            var embedKind = data.embed_kind || embedKindFor(data.content_type);
            if (embedKind === "unsupported") {
                showEmbedFailure(host, "unsupported", "", url, page);
                return;
            }
            if (!content.trim()) {
                showEmbedFailure(host, "empty", t("browser-embed-empty-body", "The page returned no content."), url, page);
                return;
            }
            var iframe = ensureIframe(host);
            if (iframe) iframe.srcdoc = embedKind === "text" ? plainTextDocument(content) : content;
            page.embedKind = null;
            page.title = String(data.title || titleFromUrl(url));
            page.url = String(data.url || url);
            page.info = page.title;
            setPageLoading(page, false);
            setPageStatus(page, t("browser-done", "Done"), "ready");
            setPageInfo(page, page.title);
            if (page === activePage()) {
                if (urlInput) urlInput.value = page.url;
                setSecurityInfo(page.url);
            }
            updateTabs();
            defaultContext();
        } catch (error) {
            if (page.loadToken !== token) return;
            if (error && error.name === "AbortError") {
                setPageLoading(page, false);
                setPageStatus(page, t("browser-stopped", "Loading stopped"), "ready");
                return;
            }
            showEmbedFailure(host, "unavailable", error && error.message, url, page);
        } finally {
            if (page.abort === controller) page.abort = null;
        }
    }

    function goBack() {
        var page = activePage();
        if (!page || (page.historyIndex || -1) <= 0) return;
        page.historyIndex -= 1;
        navigateTo(page.history[page.historyIndex], true, page);
        syncHistory();
    }

    function goForward() {
        var page = activePage();
        if (!page || page.historyIndex >= page.history.length - 1) return;
        page.historyIndex += 1;
        navigateTo(page.history[page.historyIndex], true, page);
        syncHistory();
    }

    function reload() {
        var page = activePage();
        if (!page) return;
        if (page.loading) {
            stop();
            return;
        }
        if (!page.url) {
            setBrowserStatus(t("browser-nothing-to-reload", "Nothing to reload yet."), "warn");
            return;
        }
        navigateTo(page.url, true, page);
    }

    function stop() {
        var page = activePage();
        if (!page) return;
        cancelPage(page);
        setPageLoading(page, false);
        setPageStatus(page, t("browser-stopped", "Loading stopped"), "ready");
        setPageInfo(page, page.info || page.title || "");
    }

    function goHome() {
        var page = activePage();
        var host = pageEl(state.activePage);
        if (!page || !host) return;
        cancelPage(page);
        var iframe = ensureIframe(host);
        if (iframe) { iframe.removeAttribute("srcdoc"); iframe.src = "about:blank"; }
        clearNotice(host);
        page.url = "";
        page.title = t("browser-new-tab", "New Tab");
        page.info = "";
        page.historyIndex = -1;
        page.embedKind = null;
        if (urlInput) urlInput.value = "";
        setSecurityInfo("");
        setPageLoading(page, false);
        setPageStatus(page, t("status-ready", "Ready"), "ready");
        setPageInfo(page, "");
        updateTabs();
        defaultContext();
    }

    function isOwned() {
        if (registry.active === api) return true;
        return !!(document.activeElement && root.contains && root.contains(document.activeElement));
    }

    function disposePage(page) {
        if (!page) return;
        cancelPage(page);
        if (page.pageEl && page.pageEl.remove) page.pageEl.remove();
    }

    var api = {
        root: root,
        go: navigateTo,
        back: goBack,
        forward: goForward,
        reload: reload,
        stop: stop,
        home: goHome,
        navigateSearch: function () {
            var input = q("browser-search");
            var value = input ? input.value.trim() : "";
            if (value) navigateTo(value);
        },
        focusAddress: function () {
            if (!urlInput) return;
            urlInput.focus();
            try { urlInput.select(); } catch (error) { void error; }
        },
        addTab: function () { if (tabs) tabs.addTab(); },
        closeTab: function (index) { if (tabs) tabs.closeTab(index); },
        switchTab: function (index, options) { if (tabs) tabs.switchTab(index, options); },
        tabCount: function () { return state.pages.length; },
        activeTab: function () { return state.activePage; },
        isLoading: function () { var page = activePage(); return !!(page && page.loading); },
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
                    var context = canvas.getContext("2d");
                    if (!context) { track.stop(); setBrowserStatus(t("browser-screenshot-unsupported", "Screenshots are not supported here"), "warn"); return; }
                    context.drawImage(video, 0, 0);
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
        setActive: function () { registry.active = api; },
        isOwned: isOwned,
        setControlContext: function (id, label) {
            setContext(t("browser-control-context", "Control: {control}", { control: label }), "control: " + id, "control", id);
        },
        setViewContext: defaultContext,
        assistContext: function () { return state.contextLabel || t("browser-navigation", "Browser navigation"); },
        openAssist: function () {},
        __hasAssist: false,
        setAssistHandle: function (handle) {
            state.assistHandle = handle || null;
            api.__hasAssist = !!handle;
        },
        clearNotice: function () { var page = activePage(); if (page) clearNotice(pageEl(state.activePage)); },
        recheckAssist: function () {
            if (!root.isConnected) return { allowed: false, message: t("browser-context-unavailable", "That control or error is no longer on screen. Choose it again.") };
            if (state.contextKind === "control") {
                var control = state.contextControl ? q(state.contextControl) : null;
                if (!control || !control.isConnected) {
                    return { allowed: false, message: t("browser-context-unavailable", "That control or error is no longer on screen. Choose it again.") };
                }
            }
            if (state.contextKind === "error") {
                var page = activePage();
                if (!page || page.embedKind !== state.contextEmbedKind) {
                    return { allowed: false, message: t("browser-context-unavailable", "That control or error is no longer on screen. Choose it again.") };
                }
            }
            return { allowed: true };
        },
        onDispose: function (callback) { if (typeof callback === "function") state.disposers.push(callback); }
    };

    state.pages.push({
        title: t("browser-new-tab", "New Tab"), url: "", pageEl: pageEl(0), history: [], historyIndex: -1,
        loading: false, statusText: t("status-ready", "Ready"), statusState: "ready", info: "", embedKind: null,
        abort: null, timer: null, loadToken: 0
    });

    tabs = window.GBBrowserTabs ? window.GBBrowserTabs.create({
        root: root,
        state: state,
        q: q,
        t: t,
        activePage: activePage,
        pageEl: pageEl,
        createPageContent: createPageContent,
        cancelPage: cancelPage,
        onActivated: renderActivePage,
        tabLimit: function () {
            setBrowserStatus(t("browser-tab-limit", "You can keep up to {count} tabs open.", { count: MAX_TABS }), "warn");
        },
        lastTab: function () {
            setBrowserStatus(t("browser-last-tab", "The last tab stays open. Open another tab first."), "warn");
        }
    }) : null;

    updateTabs();
    defaultContext();
    syncLoading();
    setBrowserStatus(t("status-ready", "Ready"), "ready");

    function onRootActivate() { registry.active = api; }
    root.addEventListener("pointerdown", onRootActivate, true);
    root.addEventListener("focusin", onRootActivate, true);
    root.__gbBrowserApi = api;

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
        ["go", "stop", "back", "forward", "reload", "home", "navigateSearch", "addTab", "closeTab", "switchTab",
            "screenshot", "bookmark", "setActive", "focusAddress", "openAssist", "setControlContext",
            "tabCount", "activeTab", "isLoading", "isOwned", "recheckAssist"].forEach(function (name) {
            window.GBBrowser[name] = function () {
                var target = window.GBBrowser.resolve();
                if (!target || typeof target[name] !== "function") return undefined;
                return target[name].apply(target, arguments);
            };
        });
    }

    document.addEventListener("gb:deep-link", onDeepLink);

    function onDeepLink(event) {
        var detail = event.detail || {};
        if (detail.appId !== "browser" || !detail.params || !detail.params.url) return;
        if (registry.active !== api) return;
        navigateTo(String(detail.params.url));
    }

    api.dispose = function () {
        root.removeEventListener("pointerdown", onRootActivate, true);
        root.removeEventListener("focusin", onRootActivate, true);
        document.removeEventListener("gb:deep-link", onDeepLink);
        state.pages.forEach(disposePage);
        state.disposers.forEach(function (callback) {
            try { callback(); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.dispose"); }
        });
        state.disposers = [];
        if (registry.instances[winId] === api) delete registry.instances[winId];
    };

    var startUrl = deepLinkUrl();
    if (startUrl) navigateTo(startUrl);

    function deepLinkUrl() {
        var params = window.__gbAppParams__ || {};
        if (params.url) return String(params.url);
        try { return new URLSearchParams(window.location.search).get("url") || ""; } catch (error) { return ""; }
    }
})();
