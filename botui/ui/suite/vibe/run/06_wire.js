

    var runDockRoot = null;
    var runDockObserver = null;
    var runDockDocumentWired = false;

    function mountRunDock(root) {
        if (!root || root.dataset.runDockMounted === "1") {
            if (root && runDockRoot === root) refreshRunDockView();
            return;
        }
        root.dataset.runDockMounted = "1";
        runDockRoot = root;
        bindRunDock(root);
        refreshRunDockView();
        loadRuns();
        loadSessions();
        loadTeams();
        if (window.VibeRunReview && typeof window.VibeRunReview.mount === "function") {
            window.VibeRunReview.mount();
        }
        if (window.VibeRunContext && typeof window.VibeRunContext.refresh === "function") {
            window.VibeRunContext.refresh();
        }
    }

    function refreshRunDockView() {
        if (state.run) {
            renderRunCard();
            renderEventLog();
            if (state.run.state === "running" || state.run.state === "pending" ||
                state.run.state === "awaiting_approval") {
                startPolling();
                startTicker();
            } else {
                freezeElapsed();
            }
        } else {
            var log = q("vibeRunnerLogList");
            if (log && !log.children.length) {
                var runEmpty = window.gbT
                    ? window.gbT("vibe-run-empty", "Run events appear here — use the Chat button to talk to the agent.")
                    : "Run events appear here — use the Chat button to talk to the agent.";
                log.innerHTML = '<div class="vibe-rd-empty">' + runEmpty + '</div>';
            }
        }
    }

    function unmountRunDock() {
        stopPolling();
        stopTicker();
        if (state.teamTimer) {
            clearInterval(state.teamTimer);
            state.teamTimer = null;
        }
        runDockRoot = null;
    }

    function bindRunDock(root) {
        var toggle = root.querySelector("#vibeRunDockToggle") || q("vibeRunDockToggle");
        if (toggle) {
            toggle.addEventListener("click", function () {
                var dock = root.querySelector("#vibeRunDock") || q("vibeRunDock");
                if (!dock) return;
                var collapsed = dock.classList.toggle("collapsed");
                var dockArrow = root.querySelector("#vibeRunDockArrow") || q("vibeRunDockArrow");
                if (dockArrow) {
                    dockArrow.innerHTML = window.GBIcons
                        ? window.GBIcons.html(collapsed ? "chevronRight" : "chevronDown", 13) : "";
                }
            });
        }
        root.querySelectorAll("[data-rd-collapse]").forEach(function (h) {
            if (h.dataset.collapseBound === "1") return;
            h.dataset.collapseBound = "1";
            function act(event) {
                if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
                event.preventDefault();
                var wrap = q(h.getAttribute("data-rd-collapse"));
                if (!wrap) return;
                var open = wrap.style.display !== "none";
                wrap.style.display = open ? "none" : "";
                h.setAttribute("aria-expanded", open ? "false" : "true");
                var arrow = h.querySelector(".vibe-rd-arrow");
                if (arrow) {
                    arrow.innerHTML = window.GBIcons
                        ? window.GBIcons.html(open ? "chevronRight" : "chevronDown", 13) : "";
                }
            }
            h.addEventListener("click", act);
            h.addEventListener("keydown", act);
        });
        var previewBtn = root.querySelector("#vibePreviewBtn") || q("vibePreviewBtn");
        if (previewBtn) previewBtn.addEventListener("click", previewProject);
    }

    function wireDocument() {
        if (runDockDocumentWired) return;
        runDockDocumentWired = true;
        document.addEventListener("gb:vibe-run", function (e) {
            if (e.detail && e.detail.run_id) runFocus(e.detail.run_id);
        });
        document.addEventListener("gb:vibe-project", function () {
            if (q("vibeRunsList")) loadRuns();
        });
        document.addEventListener("click", function (event) {
            var link = event.target && typeof event.target.closest === "function"
                ? event.target.closest("a[data-vibe-open-app], a[data-vibe-open-prod]")
                : null;
            if (!link) return;
            event.preventDefault();
            var pid = link.getAttribute("data-vibe-open-app") || link.getAttribute("data-vibe-open-prod");
            if (!pid) return;
            if (link.hasAttribute("data-vibe-open-app")) {
                if (window.VibeShell && window.VibeShell.toolbar &&
                    typeof window.VibeShell.toolbar.openProjectApp === "function") {
                    window.VibeShell.toolbar.openProjectApp(pid);
                }
            } else {
                openProdTab(link.getAttribute("data-vibe-open-prod-name") || "", pid, state.runId);
            }
        });
        document.addEventListener("gb-window-close", function (event) {
            var id = event && event.detail && event.detail.id;
            if (id === "vibe-run" || id === "vibe") unmountRunDock();
        });
    }

    function observeRunDock() {
        if (runDockObserver || typeof MutationObserver !== "function") return;
        function check() {
            var root = document.getElementById("vibeRunDock");
            if (root && root !== runDockRoot) mountRunDock(root);
        }
        runDockObserver = new MutationObserver(function () {
            check();
        });
        runDockObserver.observe(document.body, { childList: true, subtree: true });
        check();
    }

    function wire() {
        wireDocument();
        observeRunDock();
        loadRuns();
        loadSessions();
        loadTeams();
    }

    function init() {
        wire();
    }

    init();