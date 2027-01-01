(function () {
    "use strict";

    function create(ctx) {
        var root = ctx.root;
        var state = ctx.state;
        var q = ctx.q;
        var t = ctx.t;
        var statusText = q("browser-status-text");
        var loadingIndicator = q("browser-loading-indicator");
        var pageInfo = q("browser-page-info");
        var securityInfo = q("browser-security-info");
        var protocolIcon = q("protocol-icon");
        var urlInput = q("browser-url");

        function activePage() {
            return state.pages[state.activePage] || null;
        }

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
            var value = String(str || "").trim();
            if (!value) return false;
            if (/^(https?:\/\/|\/|about:blank)/i.test(value)) return true;
            if (/^localhost(?::\d+)?(?:[/?#]|$)/i.test(value)) return true;
            var ip = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})(?::\d+)?(?:[/?#]|$)/.exec(value);
            if (ip) return ip.slice(1, 5).every(function (octet) { return Number(octet) <= 255; });
            if (/^\d+(?:\.\d+){3}(?::\d+)?(?:[/?#]|$)/.test(value)) return false;
            if (/^localhost\./i.test(value)) return false;
            return /^[a-z0-9-]+(\.[a-z0-9-]+)+([/:?#].*)?$/i.test(value);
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

        function errorCategory(kind) {
            return t("browser-error-" + (kind || "unavailable"), kind || "unavailable");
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
            return !!url && /^https?:\/\//i.test(url) &&
                !!(window.GBOpen && typeof window.GBOpen.external === "function");
        }

        function clearNotice(host) {
            var box = host ? host.querySelector(".browser-embed-notice") : null;
            if (box) box.remove();
        }

        function notice(host, kind, message, targetUrl, page) {
            if (!host) return;
            var api = ctx.getApi ? ctx.getApi() : null;
            var nav = ctx.getNav ? ctx.getNav() : null;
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
            if (kind !== "empty" && kind !== "unsupported" && page && page.url && nav) {
                addAction(t("browser-retry", "Try again"), "browser-embed-secondary", function () {
                    nav.navigateTo(page.url, true, page);
                });
            }
            if (externalOpenAllowed(targetUrl)) {
                addAction(t("browser-open-external", "Open in a new tab"), "browser-embed-open", function () {
                    window.GBOpen.external(targetUrl);
                });
            }
            if (api && api.__hasAssist) {
                addAction(t("browser-embed-ask", "Explain this"), "browser-embed-secondary", function () {
                    setErrorContext(kind);
                    api.openAssist();
                });
            }
            addAction(t("browser-embed-dismiss", "Dismiss"), "browser-embed-secondary", function () {
                clearNotice(host);
                if (page) {
                    page.embedKind = null;
                    setPageStatus(page, t("status-ready", "Ready"), "ready");
                    setPageInfo(page, "");
                }
                if (!page || page === activePage()) defaultContext();
            });
            box.appendChild(actions);
            if (page === activePage()) {
                box.setAttribute("tabindex", "-1");
                try { box.focus({ preventScroll: true }); } catch (error) { void error; }
            }
        }

        function showEmbedFailure(host, kind, message, url, page) {
            if (!host) return;
            page = page || activePage();
            if (!page) return;
            var iframe = ensureIframe(host);
            if (iframe) { iframe.removeAttribute("srcdoc"); iframe.removeAttribute("src"); }
            page.embedKind = kind || "unavailable";
            page.info = t("browser-embed-stopped", "Loading stopped");
            setPageLoading(page, false);
            setPageStatus(page, errorStatus(kind), kind === "empty" ? "warn" : "error");
            setPageInfo(page, page.info);
            if (page === activePage()) setErrorContext(page.embedKind);
            notice(host, page.embedKind, message, url, page);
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

        return {
            activePage: activePage,
            setBrowserStatus: setBrowserStatus,
            setSecurityInfo: setSecurityInfo,
            isUrl: isUrl,
            sanitizeHtml: sanitizeHtml,
            titleFromUrl: titleFromUrl,
            createPageContent: createPageContent,
            ensureIframe: ensureIframe,
            syncLoading: syncLoading,
            setPageLoading: setPageLoading,
            setPageStatus: setPageStatus,
            setPageInfo: setPageInfo,
            errorStatus: errorStatus,
            setContext: setContext,
            defaultContext: defaultContext,
            setErrorContext: setErrorContext,
            clearNotice: clearNotice,
            showEmbedFailure: showEmbedFailure,
            renderActivePage: renderActivePage
        };
    }

    window.GBBrowserCore = { create: create };
})();
