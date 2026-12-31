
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
            case "file_transfer": return vibeShellT("vibe-run-phase-file-transfer", "file transfer");
            case "app_process": return vibeShellT("vibe-run-phase-app-process", "application process");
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

    function showRunFailure(projectName, error, projectId) {
        var text = runFailureText(projectName, error);
        var active = !projectId || String(S.projectId() || "") === String(projectId);
        if (active && typeof setRunVisual === "function") setRunVisual(false);
        if (typeof toolbarSetVibeStatus === "function") toolbarSetVibeStatus(text, "failed", projectId);
        if (active && typeof flashHint === "function") flashHint(text);
    }

    function openSharedApp(appId, params) {
        var mgr = wm();
        // Editor may be absent from the visible registry until the user
        // accepts Preview mode. Deep links handle that prompt and access checks.
        if (mgr && typeof mgr.openDeepLink === "function" &&
            (appId === "editor" || (mgr.getApp && mgr.getApp(appId)))) {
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

    function openBrowser(url) {
        /* A Browser window without a development URL is always a misleading
         * about:blank tab.  Run must prove readiness before handing control to
         * this helper; keep this guard here too because the toolbar Browser
         * command and future callers can bypass the Run path. */
        if (!url || !String(url).trim()) {
            if (typeof flashHint === "function") {
                flashHint(vibeShellT(
                    "vibe-run-failed-generic",
                    "The development run failed"
                ));
            }
            return false;
        }
        openSharedApp("browser", { url: withPreviewToken(url) });
        return true;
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
                if (String(S.projectId() || "") !== String(projectId)) return;
                openBrowser(vm.url);
                setRunVisual(true);
                flashHint(vibeShellT("vibe-run-running-dev-vm", "RUNNING ON THE DEV VM — OPENING BROWSER"));
            })
            .catch(function (error) {
                showRunFailure(S.projectName(), error, projectId);
            });
    }
