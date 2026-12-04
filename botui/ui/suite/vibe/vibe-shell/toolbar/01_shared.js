
"use strict";

    var S = window.VibeShell;

    function wm() {
        return typeof window.WindowManager !== "undefined" ? window.WindowManager : null;
    }

    function toolbarEl(tag, cls, text) {
        var node = document.createElement(tag);
        if (cls) node.className = cls;
        if (text != null) node.textContent = text;
        return node;
    }

    function openSharedApp(appId, params) {
        var mgr = wm();
        if (mgr && mgr.getApp && mgr.getApp(appId) && typeof mgr.openDeepLink === "function") {
            mgr.openDeepLink(appId, params || {}, { ownerId: "vibe" });
            return;
        }
        if (mgr && mgr.getApp && mgr.getApp(appId) && typeof mgr.launchFromMenu === "function") {
            var app = mgr.getApp(appId);
            mgr.launchFromMenu(appId, app.title, app.hxGet);
            return;
        }
        var app = (window.APPS_REGISTRY || []).find(function (a) { return a.id === appId; });
        if (app) {
            var params2 = params || {};
            var qs = Object.keys(params2).map(function (k) {
                return encodeURIComponent(k) + "=" + encodeURIComponent(String(params2[k]));
            }).join("&");
            var target = "/suite/desktop.html?app=" + encodeURIComponent(appId) + (qs ? "&" + qs : "");
            var w = window.open(target, "_blank", "noopener,noreferrer"); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openSharedApp") : console.error("openSharedApp", e); } }
        }
    }

    function openTerminal() {
        var pid = S.projectId();
        openSharedApp("terminal", pid ? { project: pid } : {});
    }

    function workspaceServeUrl(projectId) {
        if (!projectId) return Promise.reject(new Error("Select a project first"));
        return vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/files")
            .then(function (r) { return r.json(); })
            .then(function (data) {
                var files = (data && data.files) || [];
                var hasIndex = files.some(function (f) { return f === "index.html"; });
                if (!hasIndex) return null;
                var token = (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) || localStorage.getItem("token") || localStorage.getItem("id_token") || localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
                var base = window.location.origin + "/api/vibe/projects/" + encodeURIComponent(projectId) + "/serve/index.html";
                return token ? base + "?token=" + encodeURIComponent(token) : base;
            })
            .catch(function () { return null; });
    }

    function resolvePreviewUrl(projectId) {
        if (!projectId) return Promise.reject(new Error("Select a project first"));
        return vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(projectId))
            .then(function (r) { return r.json(); })
            .then(function (projectData) {
                if (projectData && projectData.success === false) throw new Error(projectData.error || "Project lookup failed");
                var project = projectData && projectData.project;
                var env = (project && (project.environment || project.env)) || "development";
                return vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/preview?env=" + encodeURIComponent(env));
            })
            .then(function (result) {
                if (typeof result === "string") return result;
                return result.json();
            })
            .then(function (data) {
                if (typeof data === "string") return data;
                var payload = data && data.data ? data.data : data;
                var url = payload && payload.preview_url;
                if (!url || !/^https?:/i.test(String(url))) throw new Error("No live preview — deploy the project first");
                return String(url);
            });
    }

    function openBrowser(url) {
        if (url) {
            url = withPreviewToken(url);
            openSharedApp("browser", { url: url });
            return;
        }
        openSharedApp("browser", {});
    }

    function withPreviewToken(url) {
        try {
            var u = new URL(url, window.location.href);
            if (u.origin !== window.location.origin) return url;
            var path = u.pathname;
            var isPreview = /^\/api\/vibe\/projects\/[^\/]+\/(vm-preview|serve)/.test(path);
            if (!isPreview || (u.search || "").indexOf("token=") !== -1) return url;
            var tok = window.getGBAccessToken ? window.getGBAccessToken() : null;
            if (!tok) {
                tok = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") ||
                    localStorage.getItem("management_token") || localStorage.getItem("token") || localStorage.getItem("gb_token") || "";
            }
            if (!tok) return url;
            u.search = (u.search ? u.search + "&" : "?") + "token=" + encodeURIComponent(tok);
            return u.toString();
        } catch (e) {
            return url;
        }
    }

    function openProjectApp(projectId) {
        if (!projectId) {
            openBrowser(null);
            return Promise.resolve();
        }
        return startDevVm(projectId)
            .then(function (vm) {
                openBrowser(vm.url);
                setRunVisual(true);
                flashHint("RUNNING ON THE DEV VM — OPENING BROWSER");
            })
            .catch(function () {
                return workspaceServeUrl(projectId)
                    .then(function (url) {
                        if (url) return url;
                        return resolvePreviewUrl(projectId);
                    })
                    .then(function (url) {
                        openBrowser(url);
                        setRunVisual(true);
                        flashHint("OPENED STATIC PREVIEW (NO VM)");
                    })
                    .catch(function () {
                        openBrowser(null);
                        flashHint("NO LIVE PREVIEW — DEPLOY TO SEE YOUR APP");
                    });
            });
    }
