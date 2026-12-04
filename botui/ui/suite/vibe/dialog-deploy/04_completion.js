(function (D) {
    "use strict";
    var M = D.__deploy;
    var D = window.VibeDialogs;
    function waitDeployFinished(runId, attempt) {
        if (!runId || attempt > 120) {
            return;  
        }
        D.api("/api/vibe/run/" + encodeURIComponent(runId)).then(function (data) {
            var runState = data && (data.state || (data.data && data.data.state));
            if (runState === "completed") {
                var grid = document.getElementById("vibeDeployMain");
                if (grid) {
                    grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">✅ Deployed — opening <b>' +
                        D.esc(M.state.projectName || "project") + "</b>…</div>";
                }
                if (M.isBotProject()) {
                    M.promoteBotProd();
                } else {
                    M.openAppTab("production");
                }
                setTimeout(M.loadHistory, 2500);
            } else if (runState === "failed" || runState === "cancelled" || runState === "aborted") {
                var gf = document.getElementById("vibeDeployMain");
                if (gf) {
                    gf.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Deploy ' + D.esc(runState) +
                        ": " + D.esc((data && data.error) || "see Runner Log for details.") + "</div>";
                }
            } else {
                setTimeout(function () { M.waitDeployFinished(runId, attempt + 1); }, 5000);
            }
        }).catch(function () {
            setTimeout(function () { M.waitDeployFinished(runId, attempt + 1); }, 5000);
        });
    }

    function isBotProject() {
        try {
            var kind = window.currentProjectKind || localStorage.getItem("gb-vibe-project-kind") || "";
            return String(kind).toLowerCase() === "bot";
        } catch (e) { return false; }
    }

    function promoteBotProd() {
        D.api("/api/vibe/projects/" + encodeURIComponent(M.state.projectId) + "/bot/deploy-prod", {
            method: "POST",
        }).then(function () {
            var slug = String(M.state.projectName || "").toLowerCase().replace(/\s+/g, "-");
            if (window.VibeShell && window.VibeShell.toolbar && window.VibeShell.toolbar.openBotChat) {
                window.VibeShell.toolbar.openBotChat(M.state.projectName || slug, "production");
            } else {
                openSharedApp("chat", {
                    bot: slug,
                    botTest: slug + "-test",
                    botProd: slug,
                    botEnv: "production",
                    botLabel: M.state.projectName || slug,
                });
            }
        }).catch(function (err) {
            var grid = document.getElementById("vibeDeployMain");
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Deploy promote failed: ' + D.esc(err) + "</div>";
        });
    }

    function openAppTab(envName) {
        var w = window.open("about:blank", "_blank");
        if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openAppTab") : console.error("openAppTab", e); } }
        if (!w) {
            var grid = document.getElementById("vibeDeployMain");
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Allow pop-ups to open the deployed app.</div>';
            return;
        }
        w.document.body.innerHTML = "<p style='font-family:system-ui;padding:24px'>Opening deployed app…</p>";
        var open = function (url) {
            if (url && (String(url).indexOf("http://") === 0 || String(url).indexOf("https://") === 0)) {
                w.location.href = url;
            } else {
                w.close();
                var grid = document.getElementById("vibeDeployMain");
                if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Deployed, but no live URL was reported.</div>';
            }
        };
        D.api("/api/vibe/projects/" + encodeURIComponent(M.state.projectId) + "/preview?env=" + encodeURIComponent(envName))
            .then(function (data) {
                var payload = data && data.data ? data.data : data;
                if (payload && payload.preview_url) { open(payload.preview_url); return; }
                var slug = String(M.state.projectName || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");
                var host = (window.location.hostname || "").split(".").slice(-2).join(".");
                open("https://" + encodeURIComponent(slug) + "." + host + "/");
            })
            .catch(function () {
                var slug = String(M.state.projectName || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");
                var host = (window.location.hostname || "").split(".").slice(-2).join(".");
                open("https://" + encodeURIComponent(slug) + "." + host + "/");
            });
    }

    M.waitDeployFinished = waitDeployFinished;
    M.isBotProject = isBotProject;
    M.promoteBotProd = promoteBotProd;
    M.openAppTab = openAppTab;
})(window.VibeDialogs);
