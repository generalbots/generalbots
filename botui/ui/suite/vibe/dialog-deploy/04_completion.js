(function (D) {
    "use strict";
    var M = D.__deploy;
    var D = window.VibeDialogs;

    function showGrid(html) {
        var grid = document.getElementById("vibeDeployMain");
        if (grid) grid.innerHTML = html;
    }

    function bindRecoveryButton(id, handler) {
        var button = document.getElementById(id);
        if (!button) return;
        if (typeof button.addEventListener === "function") button.addEventListener("click", handler);
    }

    function waitDeployFinished(runId, attempt, destination) {
        if (!runId) {
            showGrid('<div class="vibe-empty" role="status" aria-live="polite">Deploy stopped: the run reference is missing. Review the Run Dock.</div>');
            return;
        }
        if (!destination || !destination.projectId) {
            showGrid('<div class="vibe-empty" role="status" aria-live="polite">Deploy run #' +
                D.esc(runId) + ' has no stored destination — review the run before promoting anything.</div>');
            return;
        }
        if (attempt > 120) {
            M.state.pendingDeployment = { runId: runId, destination: destination };
            showGrid('<div class="vibe-empty" role="status" aria-live="polite">Deploy run #' + D.esc(runId) +
                ' for <b>' + D.esc(destination.projectName) + '</b> is still running — monitoring timed out. ' +
                'Resume without repeating completed steps. <button type="button" class="vibe-btn" id="vibeDeployResume">Resume monitoring</button></div>');
            bindRecoveryButton("vibeDeployResume", function () { M.resumeDeployment(); });
            return;
        }
        D.api("/api/vibe/run/" + encodeURIComponent(runId)).then(function (data) {
            var runState = data && (data.state || (data.data && data.data.state));
            var reportedProject = data && (data.project_id || (data.data && data.data.project_id));
            if (reportedProject && reportedProject !== destination.projectId) {
                showGrid('<div class="vibe-empty" role="alert" aria-live="assertive">Run #' + D.esc(runId) +
                    ' belongs to another project — stopped before any promotion. Review the Run Dock.</div>');
                return;
            }
            if (String(M.state.projectId || "") !== String(destination.projectId) &&
                ["completed", "failed", "cancelled", "aborted"].indexOf(String(runState)) !== -1) {
                M.state.pendingDeployment = { runId: runId, destination: destination };
                return;
            }
            if (runState === "completed") {
                M.state.lastRun = { runId: runId, destination: destination };
                if (String(M.state.projectId || "") !== String(destination.projectId)) {
                    M.state.pendingDeployment = { runId: runId, destination: destination };
                    return;
                }
                showGrid('<div class="vibe-empty" role="status" aria-live="polite">Pipeline completed for <b>' +
                    D.esc(destination.projectName) + '</b> (run #' + D.esc(runId) + ') — promoting the reviewed release…</div>');
                if (destination.kind === "bot") {
                    M.promoteBotProd(destination, runId);
                } else {
                    M.openAppTab("production", destination, runId);
                }
                setTimeout(M.loadHistory, 2500);
            } else if (runState === "failed" || runState === "cancelled" || runState === "aborted") {
                showGrid('<div class="vibe-empty" role="alert" aria-live="assertive">Pipeline ' + D.esc(runState) +
                    ' for <b>' + D.esc(destination.projectName) + '</b> (run #' + D.esc(runId) + '): ' +
                    D.esc((data && data.error) || "see Runner Log for details.") + '</div>');
            } else {
                setTimeout(function () { M.waitDeployFinished(runId, attempt + 1, destination); }, 5000);
            }
        }).catch(function () {
            setTimeout(function () { M.waitDeployFinished(runId, attempt + 1, destination); }, 5000);
        });
    }

    function resumeDeployment() {
        var pending = M.state.pendingDeployment || M.state.lastRun;
        if (!pending || !pending.runId || !pending.destination) return;
        M.state.pendingDeployment = null;
        waitDeployFinished(pending.runId, 0, pending.destination);
    }

    function isBotProject() {
        try {
            var kind = window.currentProjectKind || localStorage.getItem("gb-vibe-project-kind") || "";
            return String(kind).toLowerCase() === "bot";
        } catch (e) { return false; }
    }

    function promoteBotProd(destination, runId) {
        if (!destination || !destination.projectId) {
            showGrid('<div class="vibe-empty" role="status" aria-live="polite">Promotion needs the completed run\'s project destination. Review the Run Dock.</div>');
            return;
        }
        if (String(M.state.projectId || "") !== String(destination.projectId)) {
            M.state.pendingPromotion = { runId: runId || destination.runId || "", destination: destination };
            return;
        }
        var reference = runId || destination.runId || "";
        D.api("/api/vibe/projects/" + encodeURIComponent(destination.projectId) + "/bot/deploy-prod", {
            method: "POST",
        }).then(function (data) {
            if (data && data.success === false) throw new Error(data.error || "promotion failed");
            M.state.pendingPromotion = null;
            showGrid('<div class="vibe-empty" role="status" aria-live="polite">✅ Promotion complete for <b>' +
                D.esc(destination.projectName) + '</b> (run #' + D.esc(reference) + ').</div>');
            var slug = String(destination.projectName || "").toLowerCase().replace(/\s+/g, "-");
            if (window.VibeShell && window.VibeShell.toolbar && window.VibeShell.toolbar.openBotChat) {
                window.VibeShell.toolbar.openBotChat(destination.projectName || slug, destination.env || "production");
            } else {
                openSharedApp("chat", {
                    bot: slug,
                    botTest: slug + "-test",
                    botProd: slug,
                    botEnv: destination.env || "production",
                    botLabel: destination.projectName || slug,
                });
            }
        }).catch(function (err) {
            M.state.pendingPromotion = { runId: reference, destination: destination };
            showGrid('<div class="vibe-empty" role="alert" aria-live="assertive">Pipeline completed for <b>' +
                D.esc(destination.projectName) + '</b> (run #' + D.esc(reference) + '), but promotion failed: ' +
                D.esc(err && err.message ? err.message : err) +
                ' <button type="button" class="vibe-btn" id="vibeDeployRetryPromote">Retry promotion</button></div>');
            bindRecoveryButton("vibeDeployRetryPromote", function () { M.retryPromotion(); });
        });
    }

    function retryPromotion() {
        var pending = M.state.pendingPromotion;
        if (!pending) return;
        M.state.pendingPromotion = null;
        promoteBotProd(pending.destination, pending.runId);
    }

    function openAppTab(envName, destination, runId) {
        if (!destination || !destination.projectId) {
            showGrid('<div class="vibe-empty" role="status" aria-live="polite">Deploy completed, but the run has no stored project destination. Review the Run Dock.</div>');
            return;
        }
        if (String(M.state.projectId || "") !== String(destination.projectId)) {
            M.state.pendingDeployment = { runId: runId || destination.runId || "", destination: destination };
            return;
        }
        var reference = runId || destination.runId || "";
        var w = window.GBOpen.popup("about:blank");
        if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openAppTab") : console.error("openAppTab", e); } }
        if (!w) {
            showGrid('<div class="vibe-empty" role="alert" aria-live="assertive">Allow pop-ups to open the deployed app for ' +
                D.esc(destination.projectName) + ' (run #' + D.esc(reference) + ').</div>');
            return;
        }
        w.document.body.innerHTML = "<p style='font-family:system-ui;padding:24px'>Opening deployed app…</p>";
        var open = function (url) {
            if (url && (String(url).indexOf("http://") === 0 || String(url).indexOf("https://") === 0)) {
                w.location.href = url;
                showGrid('<div class="vibe-empty" role="status" aria-live="polite">✅ Deployed for <b>' +
                    D.esc(destination.projectName) + '</b> (run #' + D.esc(reference) + ') — app opened.</div>');
            } else {
                w.close();
                showGrid('<div class="vibe-empty" role="status" aria-live="polite">Deployed for <b>' +
                    D.esc(destination.projectName) + '</b> (run #' + D.esc(reference) + '), but no live URL was reported.</div>');
            }
        };
        D.api("/api/vibe/projects/" + encodeURIComponent(destination.projectId) + "/preview?env=" + encodeURIComponent(envName))
            .then(function (data) {
                var payload = data && data.data ? data.data : data;
                if (payload && payload.preview_url) { open(payload.preview_url); return; }
                var slug = String(destination.projectName || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");
                var host = (window.location.hostname || "").split(".").slice(-2).join(".");
                open("https://" + encodeURIComponent(slug) + "." + host + "/");
            })
            .catch(function (err) {
                w.close();
                showGrid('<div class="vibe-empty" role="alert" aria-live="assertive">Deployed for <b>' +
                    D.esc(destination.projectName) + '</b> (run #' + D.esc(reference) +
                    '), but opening it failed: ' + D.esc(err && err.message ? err.message : err) +
                    ' <button type="button" class="vibe-btn" id="vibeDeployRetryOpen">Retry open</button></div>');
                bindRecoveryButton("vibeDeployRetryOpen", function () { openAppTab(envName, destination, reference); });
            });
    }

    M.waitDeployFinished = waitDeployFinished;
    M.resumeDeployment = resumeDeployment;
    M.isBotProject = isBotProject;
    M.promoteBotProd = promoteBotProd;
    M.retryPromotion = retryPromotion;
    M.openAppTab = openAppTab;
})(window.VibeDialogs);
