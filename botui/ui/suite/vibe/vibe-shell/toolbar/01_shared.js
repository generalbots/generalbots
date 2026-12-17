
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

    function vibeShellT(key, fallback, params) {
        var value = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (value == null) value = fallback == null ? key : fallback;
        if (!params) return String(value);
        return Object.keys(params).reduce(function (out, name) {
            var pattern = new RegExp("\\{\\s*\\$?\\s*" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
            return out.replace(pattern, String(params[name] == null ? "" : params[name]));
        }, String(value));
    }

    function runFailurePhaseLabel(phase) {
        switch (String(phase || "")) {
            case "provision": return vibeShellT("vibe-run-phase-provision", "VM provisioning");
            case "start": return vibeShellT("vibe-run-phase-start", "VM start");
            case "file_transfer": return vibeShellT("vibe-run-phase-file_transfer", "file transfer");
            case "app_process": return vibeShellT("vibe-run-phase-app_process", "application process");
            case "readiness": return vibeShellT("vibe-run-phase-readiness", "readiness check");
            case "preview": return vibeShellT("vibe-run-phase-preview", "preview proxy");
            case "workspace": return vibeShellT("vibe-run-phase-workspace", "workspace files");
            default: return vibeShellT("vibe-run-phase-unknown", "development run");
        }
    }

    function runFailureText(projectName, error) {
        var reason = error && error.message
            ? String(error.message)
            : vibeShellT("vibe-run-failed-generic", "The development run failed");
        var phase = runFailurePhaseLabel(error && error.phase);
        return vibeShellT(
            "vibe-run-failed-status",
            "{project} failed during {phase} — {reason}. Press Run to retry.",
            {
                project: projectName || vibeShellT("vibe-projects-unnamed", "Unnamed project"),
                phase: phase,
                reason: reason
            }
        );
    }

    function showRunFailure(projectName, error) {
        var text = runFailureText(projectName, error);
        if (typeof setRunVisual === "function") setRunVisual(false);
        if (typeof toolbarSetVibeStatus === "function") toolbarSetVibeStatus(text, "failed");
        if (typeof flashHint === "function") flashHint(text);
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
            var w = window.GBOpen.external(target); if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openSharedApp") : console.error("openSharedApp", e); } }
        }
    }

    function openTerminal() {
        var pid = S.projectId();
        if (!pid) {
            openSharedApp("terminal", {});
            return;
        }
        var env = "";
        try {
            if (typeof knownProjects !== "undefined" && Array.isArray(knownProjects)) {
                var project = knownProjects.find(function (p) {
                    var id = p && (p.project_id != null ? p.project_id : p.id);
                    return id != null && String(id) === String(pid);
                });
                if (project) env = project.environment || project.env || "";
            }
        } catch (e) { /* project list not loaded yet */ }
        if (!env) {
            var currentPid = (typeof window.currentProjectId !== "undefined" && window.currentProjectId) || S.projectId();
            if (currentPid && String(currentPid) === String(pid)) {
                env = window.vibeEnvironment || window.currentEnvironment || "";
            }
        }
        openSharedApp("terminal", { project: pid, environment: env || "development" });
    }

    function workspaceServeUrl(projectId) {
        if (!projectId) return Promise.reject(new Error("Select a project first"));
        return vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/files")
            .then(function (r) { return r.json(); })
            .then(function (data) {
                var files = (data && data.files) || [];
                var hasIndex = files.some(function (f) { return f === "index.html"; });
                if (!hasIndex) return null;
                /* #3622 — same-origin serve route: the HttpOnly session cookie
                 * authenticates the iframe, so the JWT never goes in the URL. */
                return window.location.origin + "/api/vibe/projects/" + encodeURIComponent(projectId) + "/serve/index.html";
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
                if (!url || !/^https?:/i.test(String(url))) {
                    throw new Error(vibeShellT("vibe-run-preview-unavailable", "No live preview is available — press Run to start the project."));
                }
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
        /* #3622 — previews opened in the same origin carry the HttpOnly session
         * cookie, so no `?token=` is appended. An external dev-VM URL belongs to
         * another origin and is returned unchanged; it must use the server-side
         * preview hop instead of receiving this JWT. */
        return url;
    }

    function openProjectApp(projectId) {
        if (!projectId) {
            flashHint(vibeShellT("vibe-run-select-project", "SELECT A PROJECT FIRST"));
            return Promise.resolve();
        }
        return startDevVm(projectId)
            .then(function (vm) {
                openBrowser(vm.url);
                setRunVisual(true);
                flashHint(vibeShellT("vibe-run-running-dev-vm", "RUNNING ON THE DEV VM — OPENING BROWSER"));
            })
            .catch(function (error) {
                showRunFailure(S.projectName(), error);
            });
    }
