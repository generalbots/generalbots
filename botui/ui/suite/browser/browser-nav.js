(function () {
    "use strict";

    function create(ctx) {
        var root = ctx.root;
        var state = ctx.state;
        var q = ctx.q;
        var t = ctx.t;
        var core = ctx.core;
        var API_BASE = ctx.apiBase;
        var LOAD_TIMEOUT_MS = ctx.timeoutMs;
        var APP_FRAME_SANDBOX = "allow-same-origin allow-scripts allow-forms allow-popups";
        var REMOTE_FRAME_SANDBOX = "allow-scripts allow-forms allow-popups allow-modals";
        var urlInput = q("browser-url");

        function activePage() {
            return state.pages[state.activePage] || null;
        }

        function pageEl(index) {
            return root.querySelector('.browser-page[data-page="' + index + '"]');
        }

        /* Index 0 is a real history position, so only null/undefined mean
           "no entry yet". A truthiness test treated 0 as absent and dropped
           the first entry on the second navigation. */
        function historyIndex(page) {
            return page && page.historyIndex != null ? page.historyIndex : -1;
        }

        function recordVisit(page, url) {
            page.history = page.history.slice(0, historyIndex(page) + 1);
            page.history.push(url);
            page.historyIndex = page.history.length - 1;
        }

        function syncHistory() {
            var page = activePage();
            if (!page) return;
            var back = q("btn-back");
            var forward = q("btn-forward");
            var index = historyIndex(page);
            if (back) back.disabled = index <= 0;
            if (forward) forward.disabled = index >= page.history.length - 1;
        }

        function authHeaders() {
            var security = window.GBSecurity;
            return security && typeof security.buildAuthHeaders === "function"
                ? security.buildAuthHeaders({}) : {};
        }

        function cancelPage(page) {
            if (!page) return;
            if (ctx.onPageCancelled) ctx.onPageCancelled(page);
            page.loadToken = (page.loadToken || 0) + 1;
            if (page.timer) { clearTimeout(page.timer); page.timer = null; }
            if (page.abort) {
                try { page.abort.abort(); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.cancel"); }
                page.abort = null;
            }
        }

        function notifyVisited(page) {
            if (!page || typeof ctx.onVisited !== "function") return;
            ctx.onVisited(page.url || "", page.title || "");
        }

        function navigateSameOrigin(url, page, preview, staticSite) {
            var index = state.pages.indexOf(page);
            var host = pageEl(index);
            var iframe = core.ensureIframe(host);
            if (!host || !iframe) return false;
            // Workspace HTML can contain arbitrary project scripts. Keep the
            // static preview in an opaque origin, separate from the Suite.
            var sandbox = staticSite ? "allow-scripts" : APP_FRAME_SANDBOX;
            if (iframe.getAttribute("sandbox") !== sandbox) iframe.setAttribute("sandbox", sandbox);
            core.clearNotice(host);
            cancelPage(page);
            var token = page.loadToken;
            page.find = { query: "", count: 0 };
            page.url = url;
            page.title = core.titleFromUrl(url);
            page.info = t("browser-loading", "Loading…");
            core.setPageLoading(page, true);
            core.setPageInfo(page, page.info);
            ctx.updateTabs();
            if (page === activePage()) {
                if (urlInput) urlInput.value = url;
                core.setSecurityInfo(url);
            }
            iframe.onload = function () {
                if (page.loadToken !== token) return;
                // The preview document navigates inside the same iframe. Keep
                // observing this project until a new navigation cancels it.
                if (!preview) iframe.onload = null;
                if (preview && !page.loading) {
                    var frameUrl = currentFrameUrl(page);
                    if (!frameUrl || frameUrl === page.url) return;
                    var next = new URL(frameUrl);
                    var initial = new URL(url);
                    if (next.pathname !== initial.pathname || next.searchParams.has("token") ||
                        next.searchParams.get("port") !== initial.searchParams.get("port")) return;
                    recordVisit(page, frameUrl);
                    page.url = frameUrl;
                    if (page === activePage()) {
                        if (urlInput) urlInput.value = frameUrl;
                        syncHistory();
                    }
                }
                iframe.onerror = null;
                if (page.timer) { clearTimeout(page.timer); page.timer = null; }
                try {
                    var docTitle = iframe.contentDocument && iframe.contentDocument.title;
                    if (docTitle && docTitle.trim()) page.title = docTitle.trim();
                    if (!staticSite && !iframe.contentDocument) {
                        core.showEmbedFailure(host, "blocked",
                            t("browser-embed-blocked-body", "The site refused to be embedded."), url, page);
                        return;
                    }
                } catch (error) { void error; }
                page.embedKind = null;
                core.setPageLoading(page, false);
                core.setPageStatus(page, t("browser-done", "Done"), "ready");
                core.setPageInfo(page, page.title);
                ctx.updateTabs();
                if (page === activePage()) core.defaultContext();
                notifyVisited(page);
            };
            iframe.onerror = function () {
                if (page.loadToken !== token) return;
                iframe.onload = null;
                iframe.onerror = null;
                if (page.timer) { clearTimeout(page.timer); page.timer = null; }
                cancelPage(page);
                core.showEmbedFailure(host, "unavailable", t("browser-embed-failed", "The page did not load."), url, page);
            };
            page.timer = setTimeout(function () {
                if (page.loadToken !== token) return;
                iframe.onload = null;
                iframe.onerror = null;
                page.timer = null;
                cancelPage(page);
                core.showEmbedFailure(host, "unavailable", t("browser-load-timeout", "The page did not respond. Loading has stopped."), url, page);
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
                if (page === activePage()) core.setBrowserStatus(t("browser-nothing-to-load", "Enter an address to open."), "warn");
                return;
            }
            if (!core.isUrl(url)) url = "https://www.google.com/search?q=" + encodeURIComponent(url);
            else if (!/^[a-z][a-z0-9+.-]*:/i.test(url) && url.charAt(0) !== "/") url = "https://" + url;
            if (!skipHistory) recordVisit(page, url);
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
                    navigateSameOrigin(target.href, page, isPreview, isWorkspace && target.searchParams.get("preview") === "static");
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
            core.showEmbedFailure(host, "blocked", message, page ? page.url : "", page);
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
                core.sanitizeHtml(content) + "</pre>";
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
            core.clearNotice(host);
            core.setPageLoading(page, true);
            core.setPageInfo(page, t("browser-loading", "Loading…"));
            if (page === activePage()) {
                core.setSecurityInfo(url);
                if (urlInput) urlInput.value = url;
            }
            page.timer = setTimeout(function () {
                if (page.loadToken !== token) return;
                page.timer = null;
                cancelPage(page);
                core.showEmbedFailure(host, "unavailable", t("browser-load-timeout", "The page did not respond. Loading has stopped."), url, page);
            }, LOAD_TIMEOUT_MS);
            try {
                var response = await fetch(API_BASE + "/proxy?url=" + encodeURIComponent(url), {
                    headers: authHeaders(),
                    signal: controller ? controller.signal : undefined
                });
                if (page.loadToken !== token) return;
                if (!response.ok) {
                    var detail = await readErrorDetail(response);
                    if (page.loadToken !== token) return;
                    var kind = proxyErrorKind(response.status);
                    var message = kind === "restricted" ? t("browser-auth-required", "Sign in to load this page") :
                        t("browser-http-error", "The page returned an error") + " (" + response.status + ")" +
                        (detail ? " · " + detail : "");
                    core.showEmbedFailure(host, kind, message, url, page);
                    return;
                }
                var data = await response.json();
                if (page.loadToken !== token) return;
                if (state.pages.indexOf(page) === -1) return;
                var targetStatus = Number(data.status || 0);
                if (targetStatus >= 400) {
                    core.showEmbedFailure(host, "unavailable",
                        t("browser-http-status", "The page returned HTTP {status}.", { status: targetStatus }), url, page);
                    return;
                }
                var content = String(data.content == null ? "" : data.content);
                var embedKind = data.embed_kind || embedKindFor(data.content_type);
                if (embedKind === "unsupported") {
                    core.showEmbedFailure(host, "unsupported", "", url, page);
                    return;
                }
                if (!content.trim()) {
                    core.showEmbedFailure(host, "empty", t("browser-embed-empty-body", "The page returned no content."), url, page);
                    return;
                }
                var iframe = core.ensureIframe(host);
                if (iframe) {
                    if (iframe.getAttribute("sandbox") !== REMOTE_FRAME_SANDBOX) iframe.setAttribute("sandbox", REMOTE_FRAME_SANDBOX);
                    iframe.srcdoc = embedKind === "text" ? plainTextDocument(content) : content;
                }
                page.embedKind = null;
                page.title = String(data.title || core.titleFromUrl(url));
                page.url = String(data.url || url);
                page.info = page.title;
                core.setPageLoading(page, false);
                core.setPageStatus(page, t("browser-done", "Done"), "ready");
                core.setPageInfo(page, page.title);
                if (page === activePage()) {
                    if (urlInput) urlInput.value = page.url;
                    core.setSecurityInfo(page.url);
                }
                ctx.updateTabs();
                if (page === activePage()) core.defaultContext();
                notifyVisited(page);
            } catch (error) {
                if (page.loadToken !== token) return;
                if (error && error.name === "AbortError") {
                    core.setPageLoading(page, false);
                    core.setPageStatus(page, t("browser-stopped", "Loading stopped"), "ready");
                    return;
                }
                core.showEmbedFailure(host, "unavailable", error && error.message, url, page);
            } finally {
                if (page.loadToken === token && page.timer) { clearTimeout(page.timer); page.timer = null; }
                if (page.abort === controller) page.abort = null;
            }
        }

        function restoreVisit(page) {
            if (page.history[page.historyIndex] === "") {
                showHome(page);
                return;
            }
            navigateTo(page.history[page.historyIndex], true, page);
        }

        function goBack() {
            var page = activePage();
            if (!page || historyIndex(page) <= 0) return;
            page.historyIndex -= 1;
            restoreVisit(page);
        }

        function goForward() {
            var page = activePage();
            if (!page || historyIndex(page) >= page.history.length - 1) return;
            page.historyIndex += 1;
            restoreVisit(page);
        }

        function currentFrameUrl(page) {
            var host = pageEl(state.pages.indexOf(page));
            var iframe = host ? host.querySelector("iframe.browser-canvas") : null;
            if (!iframe || !iframe.contentWindow) return "";
            try {
                var loc = iframe.contentWindow.location;
                if (loc && loc.href && loc.href !== "about:blank" &&
                    loc.origin === window.location.origin) return loc.href;
            } catch (error) {
                void error;
            }
            return "";
        }

        function reload() {
            var page = activePage();
            if (!page) return;
            if (page.loading) {
                stop();
                return;
            }
            if (!page.url) {
                core.setBrowserStatus(t("browser-nothing-to-reload", "Nothing to reload yet."), "warn");
                return;
            }
            var frameUrl = currentFrameUrl(page);
            if (frameUrl) {
                navigateTo(frameUrl, true, page);
                return;
            }
            navigateTo(page.url, true, page);
        }

        function stop() {
            var page = activePage();
            if (!page) return;
            cancelPage(page);
            core.setPageLoading(page, false);
            core.setPageStatus(page, t("browser-stopped", "Loading stopped"), "ready");
            core.setPageInfo(page, page.info || page.title || "");
        }

        function goHome() {
            var page = activePage();
            if (!page) return;
            // Home is a visit, but pressing Home again must not trap Back on a blank page.
            if (page.url) recordVisit(page, "");
            showHome(page);
        }

        function showHome(page) {
            var host = pageEl(state.activePage);
            if (!host) return;
            cancelPage(page);
            var iframe = core.ensureIframe(host);
            if (iframe) {
                if (iframe.getAttribute("sandbox") !== APP_FRAME_SANDBOX) iframe.setAttribute("sandbox", APP_FRAME_SANDBOX);
                iframe.removeAttribute("srcdoc");
                iframe.src = "about:blank";
            }
            core.clearNotice(host);
            page.url = "";
            page.title = t("browser-new-tab", "New Tab");
            page.info = "";
            page.embedKind = null;
            if (urlInput) urlInput.value = "";
            core.setSecurityInfo("");
            core.setPageLoading(page, false);
            core.setPageStatus(page, t("status-ready", "Ready"), "ready");
            core.setPageInfo(page, "");
            ctx.updateTabs();
            syncHistory();
            core.defaultContext();
        }

        return {
            navigateTo: navigateTo,
            goBack: goBack,
            goForward: goForward,
            reload: reload,
            stop: stop,
            goHome: goHome,
            cancelPage: cancelPage,
            syncHistory: syncHistory
        };
    }

    window.GBBrowserNav = { create: create };
})();
