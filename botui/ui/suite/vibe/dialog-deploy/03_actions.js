(function (D) {
    "use strict";
    var M = D.__deploy;
    var D = window.VibeDialogs;
    function probeEnv() {
        if (!M.state.projectId) return;
        var proj = M.state.projects.find(function (x) { return x.id === M.state.projectId; });
        var env = (proj && (proj.environment || proj.env)) || "production";
        var grid = document.getElementById("vibeDeployMain");
        if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Probing environment (' + D.esc(env) + ")...</div>";
        D.api("/api/vibe/projects/" + encodeURIComponent(M.state.projectId) + "/envs/" + encodeURIComponent(env) + "/probe", {
            method: "POST",
            body: {},
        }).then(function (data) {
            var probe = (data && data.probe) || (data && data.data && data.data.probe) || (data && data.data && data.data.data && data.data.data.probe);
            var url = probe && probe.url;
            var html = "";
            if (url) {
                html += '<div class="vibe-card" style="margin-bottom:10px;padding:12px;border:1px solid var(--id-accent,#84d669);">' +
                    '<div style="font-size: var(--id-text-xs);color:var(--text-muted);margin-bottom:6px;">🚀 OPEN YOUR APP</div>' +
                    '<a href="' + D.esc(url) + '" target="_blank" rel="noopener noreferrer" style="font-size: var(--id-text-sm);font-weight:700;color:var(--id-accent-text,#84d669);text-decoration:none;">' +
                    D.esc(url) + " ↗</a>" +
                    '<div style="font-size: var(--id-text-xs);color:var(--text-muted);margin-top:6px;">env ' + D.esc(env) +
                    (probe.http_code ? " · http " + probe.http_code : "") +
                    (probe.ok ? " · UP" : " · down") + "</div></div>";
            } else if (probe && probe.running === false) {
                html += '<div class="vibe-empty">Container not running — launch the deploy pipeline.</div>';
            }
            html += '<div class="vibe-diff"><pre>' + D.esc(JSON.stringify(data || {}, null, 2)) + "</pre></div>";
            if (grid) grid.innerHTML = html;
        }).catch(function (err) {
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Probe error: ' + D.esc(err) + "</div>";
        });
    }

    function promoteSite() {
        if (!M.state.projectId) return;
        var grid = document.getElementById("vibeDeployMain");
        if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Promoting the tested release to the public site…</div>';
        D.api(
            "/api/vibe/projects/" + encodeURIComponent(M.state.projectId) + "/site/promote",
            { method: "POST", body: {} }
        ).then(function (data) {
            var url = data && (data.url || (data.data && data.data.url));
            if (grid) {
                grid.innerHTML = '<div class="vibe-card" style="margin-bottom:10px;padding:12px;border:1px solid var(--id-accent,#84d669);">' +
                    '<div style="font-size: var(--id-text-xs);color:var(--text-muted);margin-bottom:6px;">✅ PUBLIC SITE UPDATED</div>' +
                    (url
                        ? '<a href="' + D.esc(url) + '" target="_blank" rel="noopener noreferrer" style="font-size: var(--id-text-sm);font-weight:700;color:var(--id-accent-text,#84d669);text-decoration:none;">' + D.esc(url) + " ↗</a>"
                        : "<div>Promoted.</div>") +
                    "</div>";
            }
            M.loadHistory();
            M.loadSecurity();
        }).catch(function (err) {
            var message = err && err.message ? err.message : String(err);
            if (grid) {
                grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Promote unavailable: ' + D.esc(message) +
                    ' — publish the project to its test site first.</div>';
            }
        });
    }

    function previewApp() {
        if (!M.state.projectId) return;
        var previewWindow = window.GBOpen.popup("about:blank");
        if (previewWindow) { try { previewWindow.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "previewApp") : console.error("previewApp", e); } }
        if (!previewWindow) {
            var grid = document.getElementById("vibeDeployMain");
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Allow pop-ups to open the app preview.</div>';
            return;
        }
        previewWindow.document.body.innerHTML = "<p style='font-family:system-ui;padding:24px'>Resolving project preview…</p>";
        D.api("/api/vibe/projects/" + encodeURIComponent(M.state.projectId)).then(function (projectData) {
            var project = projectData && projectData.project;
            var env = (project && (project.environment || project.env)) || "development";
            return D.api("/api/vibe/projects/" + encodeURIComponent(M.state.projectId) + "/preview?env=" + encodeURIComponent(env));
        }).then(function (data) {
            var payload = data && data.data ? data.data : data;
            var url = payload && payload.preview_url;
            if (!url || (String(url).indexOf("http://") !== 0 && String(url).indexOf("https://") !== 0)) {
                previewWindow.close();
                var grid = document.getElementById("vibeDeployMain");
                if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">No live URL yet. Deploy the project first.</div>';
                return;
            }
            previewWindow.location.href = url;
        }).catch(function (err) {
            previewWindow.close();
            var grid = document.getElementById("vibeDeployMain");
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Preview error: ' + D.esc(err) + "</div>";
        });
    }

    function deployPipeline() {
        if (!M.state.projectId) return;
        var projectId = M.state.projectId;
        var proj = M.state.projects.find(function (x) { return x.id === projectId; });
        var projName = proj ? proj.name : (M.state.projectName || "project");
        M.state.projectName = projName;
        var destination = {
            projectId: projectId,
            projectName: projName,
            kind: M.isBotProject() ? "bot" : "app",
            env: M.state.env || "production",
            release: null,
            runId: null,
        };
        var grid = document.getElementById("vibeDeployMain");
        if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Launching deploy pipeline (fully automated)...</div>';
        D.api("/api/vibe/run", {
            method: "POST",
            body: {
                intent: "Deploy " + projName,
                use_case: "software_development",
                pipeline_mode: "deploy",
                auto_approve: false,
                project_id: projectId,
                project_name: projName,
            },
        }).then(function (data) {
            if (data && data.success) {
                destination.runId = data.run_id || null;
                destination.release = data.release || data.commit || data.revision || data.run_id || null;
                M.state.lastRun = { runId: destination.runId, destination: destination };
                if (grid) {
                    grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Deploy pipeline started for <b>' +
                        D.esc(projName) + "</b> (run #" + D.esc(destination.runId || "?") +
                        ") — approve stages in the Run Dock.</div>";
                }
                setTimeout(M.loadHistory, 8000);
                M.waitDeployFinished(destination.runId, 0, destination);
            } else {
                var startFail = window.gbT ? window.gbT("vibe-deploy-start-failed", "Deploy start failed for") : "Deploy start failed for";
                if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">' + D.esc(startFail) + ' ' + D.esc(projName) + ': ' + D.esc((data && data.error) || "unknown") + "</div>";
            }
        }).catch(function (err) {
            var deployFail = window.gbT ? window.gbT("vibe-deploy-error", "Deploy error for") : "Deploy error for";
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">' + D.esc(deployFail) + ' ' + D.esc(projName) + ': ' + D.esc(err) + "</div>";
        });
    }

    M.probeEnv = probeEnv;
    M.promoteSite = promoteSite;
    M.previewApp = previewApp;
    M.deployPipeline = deployPipeline;
})(window.VibeDialogs);
