(function () {
    "use strict";

    var WM = window.WindowManager;
    if (!WM) return;

    if (/[?&]isolated=1/.test(window.location.search)) return;

    var MOVED = {
        "vibe-graph": { elId: "vibeGraphPanel", title: "Knowledge Graph", display: "flex", size: { w: "90vw", h: "90vh" } },
        "vibe-metrics": { elId: "vibeMetricsPanel", title: "Metrics", display: "flex", size: { w: "520px", h: "420px" } },
        "vibe-newproject": { elId: "vibeNewProjectModal", title: "New Project", display: "flex", popup: true, size: { w: "540px", h: "480px" } },
        "vibe-members": { elId: "vibeMembersModal", title: "Project Members", display: "flex", popup: true, size: { w: "560px", h: "auto" } },
    };

    var RUN_DOCK_PARTIAL = "/suite/partials/vibe-run-panel.html?v=19";

    function stashHost() {
        var host = document.getElementById("vibeHiddenPanels");
        if (!host) {
            host = document.createElement("div");
            host.id = "vibeHiddenPanels";
            host.style.display = "none";
            var vibeWindow = document.getElementById("vibeWindow");
            (vibeWindow || document.body).appendChild(host);
        }
        return host;
    }

    function stripInlineGeometry(el) {
        if (!el) return;
        el.removeAttribute("style");
        if (el.id === "vibeMembersModal") {
            var card = el.querySelector(":scope > div");
            if (card) card.removeAttribute("style");
        }
    }

    function dedupeGhosts() {
        var ids = ["vibeGraphPanel", "vibeMetricsPanel",
                   "vibeNewProjectModal", "vibeMembersModal", "vibeDialogMask",
                   "vibeExecOverlay"];
        ids.forEach(function (id) {
            var all = Array.prototype.slice.call(document.querySelectorAll("#" + id));
            if (all.length <= 1) return;
            var keep = all[all.length - 1];
            all.slice(0, -1).forEach(function (stale) {
                if (typeof WM !== "undefined" && WM && keep && stale.compareDocumentPosition(keep) & Node.DOCUMENT_POSITION_FOLLOWING) {
                    stale.remove();
                }
            });
        });
    }

    function openMoved(id) {
        var spec = MOVED[id];
        if (!spec) return;
        if (WM.getWindow(id)) {
            var wmBody = document.getElementById("window-body-" + id);
            var fresh = document.getElementById(spec.elId);
            if (wmBody && fresh && wmBody.contains(fresh) === false) {
                var stale = wmBody.querySelector("#" + spec.elId);
                if (stale) stale.remove();
                fresh.classList.add("vibe-tool-relocated");
                stripInlineGeometry(fresh);
                wmBody.appendChild(fresh);
            }
            var activeEl = document.getElementById(spec.elId);
            if (activeEl) {
                activeEl.style.display = activeEl.getAttribute("data-vibe-panel-display") || spec.display || "flex";
            }
            WM.focusWindow(id);
            return;
        }
        var el = document.getElementById(spec.elId);
        if (!el) return;
        var body = WM.openToolWindowBody(id, spec.title, {
            popup: !!spec.popup,
            ownerId: "vibe",
        });
        if (!body) return;
        el.classList.add("vibe-tool-relocated");
        if (spec.popup) el.classList.add("vibe-popup-panel");
        stripInlineGeometry(el);
        el.style.display = el.getAttribute("data-vibe-panel-display") || spec.display || "flex";
        body.appendChild(el);
        var gbContent = body.querySelector(".gb-window-content");
        if (gbContent) gbContent.style.display = "none";
        var gbLoading = body.querySelector(".gb-window-loading");
        if (gbLoading) gbLoading.style.display = "none";
        if (spec.size) {
            var winEl = document.getElementById("window-" + id);
            if (winEl) {
                if (spec.size.w) winEl.style.width = spec.size.w;
                if (spec.size.h) {
                    var tb = document.getElementById("taskbar");
                    var tbH = tb ? tb.getBoundingClientRect().height : 0;
                    var maxH = Math.max(240, window.innerHeight - tbH - 24);
                    var h = parseInt(spec.size.h, 10);
                    if (!isNaN(h)) {
                        winEl.style.height = Math.min(h, maxH) + "px";
                    } else {
                        winEl.style.height = "auto";
                        winEl.style.maxHeight = maxH + "px";
                        winEl.style.overflow = "auto";
                    }
                }
            }
        }
    }

    function openRunDock() {
        if (WM.getWindow("vibe-run")) {
            WM.focusWindow("vibe-run");
            return;
        }
        WM.openToolWindow("vibe-run", "Run Dock", RUN_DOCK_PARTIAL, {}, { ownerId: "vibe" });
        var wins = document.querySelectorAll("#window-vibe-run");
        var winEl = wins.length ? wins[wins.length - 1] : null;
        if (winEl) {
            winEl.style.top = "10px";
            winEl.style.height = "80vh";
        }
    }

    function closeVibeSubwindows() {
        var subs = [
            "vibe-run", "canvas", "vibe-graph", "vibe-metrics",
            "vibe-newproject", "vibe-members",
            "vibe-tool-project", "vibe-tool-terminal", "vibe-tool-browser",
            "terminal", "browser", "chat",
        ];
        subs.forEach(function (id) {
            if (WM.getWindow(id)) WM.close(id);
        });
        (WM.openWindows || []).slice().forEach(function (w) {
            if (w.ownerId === "vibe" && w.id !== "vibe") WM.close(w.id);
        });
    }

    (function init() {
        dedupeGhosts();
        requestAnimationFrame(function () { dedupeGhosts(); });
        requestAnimationFrame(function () {
            requestAnimationFrame(dedupeGhosts);
        });

        var hidden = {
            "vibeGraphPanel": "flex",
            "vibeMetricsPanel": "flex",
            "vibeNewProjectModal": "flex",
            "vibeMembersModal": "flex",
        };
        Object.keys(hidden).forEach(function (elId) {
            var el = document.getElementById(elId);
            if (!el) return;
            stripInlineGeometry(el);
            el.setAttribute("data-vibe-panel-display", hidden[elId]);
            el.style.display = "none";
        });

        var host = document.getElementById("vibeRunDockHost");
        if (host) {
            host.removeAttribute("hx-get");
            host.removeAttribute("hx-trigger");
            host.innerHTML = "";
        }
    })();

    document.addEventListener("gb-window-close", function (e) {
        var id = e.detail && e.detail.id;
        if (id === "vibe") {
            Object.keys(MOVED).forEach(function (childId) {
                if (WM.getWindow(childId)) WM.close(childId);
            });
            if (WM.getWindow("vibe-run")) WM.close("vibe-run");
            var pid = window.currentProjectId || null;
            if (pid && window.VibeShell && window.VibeShell.toolbar &&
                typeof window.VibeShell.toolbar.stopDevVm === "function") {
                window.VibeShell.toolbar.stopDevVm(pid);
            }
            return;
        }
        if (MOVED[id]) {
            if (id === "vibe-metrics" && window.VibeMetrics && typeof window.VibeMetrics.close === "function") {
                window.VibeMetrics.close();
            }
            var el = document.getElementById(MOVED[id].elId);
            if (el) {
                stashHost().appendChild(el);
                el.style.display = "none";
            }
        }
    });

    function selectedProjectIdOrDefault() {
        if (typeof window.currentProjectId !== "undefined" && window.currentProjectId) {
            return window.currentProjectId;
        }
        try {
            return (
                sessionStorage.getItem("gb-vibe-project-id") ||
                localStorage.getItem("gb-vibe-project-id") ||
                null
            );
        } catch (e) {
            return null;
        }
    }

    window.VibeWindows = {
        openRunDock: openRunDock,
        openAssistant: function () {
            if (WM && typeof WM.openDeepLink === "function") {
                WM.openDeepLink("chat", {}, { ownerId: "vibe" });
            } else if (window.VibeShell && window.VibeShell.toolbar) {
                window.VibeShell.toolbar.openChat();
            }
        },
        openCanvas: function () {
            dedupeGhosts();
            var pid = (typeof currentProjectId !== "undefined" && currentProjectId) || "";
            WM.openDeepLink("canvas", pid ? { project: pid } : {}, { ownerId: "vibe" });
        },
        openProjectInfo: function () {
            dedupeGhosts();
            var pid = selectedProjectIdOrDefault();
            if (!pid) {
                if (window.VibeShell && window.VibeShell.toolbar && typeof window.VibeShell.toolbar.flashHint === "function") {
                    window.VibeShell.toolbar.flashHint("SELECT A PROJECT FIRST");
                }
                return;
            }
            var show = function (p) {
                if (!p) {
                    p = {
                        id: pid,
                        name: String(window.currentProject || pid),
                        project_type: window.currentProjectKind || "",
                    };
                } else if (!p.project_type) {
                    p = Object.assign({}, p, { project_type: window.currentProjectKind || "" });
                }
                if (typeof window.showProjectInfo === "function") {
                    window.showProjectInfo(p);
                }
            };
            vibeAuthFetch("/api/vibe/projects")
                .then(function (r) {
                    if (!r.ok) throw new Error("Project lookup failed");
                    return r.json();
                })
                .then(function (d) {
                    var rows = (d && d.projects) || (d && d.data && d.data.projects) || (Array.isArray(d) ? d : []) || [];
                    var p = rows.find(function (row) {
                        return String(row.project_id || row.id) === String(pid);
                    });
                    show(p);
                })
                .catch(function () { show(null); });
        },
        openGraph: function () {
            openMoved("vibe-graph");
            var winEl = document.getElementById("window-vibe-graph");
            if (winEl) {
                winEl.style.width = "90vw";
                winEl.style.height = "90vh";
                winEl.style.left = (window.innerWidth * 0.05) + "px";
                winEl.style.top = (window.innerHeight * 0.05) + "px";
            }
            if (window.VibeGraph) window.VibeGraph.togglePanel(true);
        },
        openMetrics: function () {
            openMoved("vibe-metrics");
            if (window.VibeMetrics) window.VibeMetrics.open();
        },
        openNewProject: function () { openMoved("vibe-newproject"); },
        closeVibeSubwindows: closeVibeSubwindows,
        openMembers: function () { openMoved("vibe-members"); },
    };
})();
