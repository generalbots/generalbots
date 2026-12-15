(function (D) {
    "use strict";
    var M = D.__deploy = D.__deploy || {};
    var D = window.VibeDialogs;
    M.state = { projects: [], projectId: null, history: [] };

    function sidebar() {
        var box = document.createElement("div");
        box.className = "vibe-dialog-sidebar";

        var head = D.el("div", "vibe-dialog-title");
        head.textContent = "DEPLOYMENTS";
        head.style.padding = "10px";

        var projBar = D.el("div", "vibe-commit-box");
        var sel = D.el("select", "vibe-select");
        sel.id = "vibeDeployProject";
        sel.innerHTML = "<option>no project</option>";
        sel.style.width = "100%";
        sel.addEventListener("change", function () {
            M.state.projectId = sel.value || null;
            var label = document.getElementById("vibeDeployLabel");
            var project = M.state.projects.find(function (item) { return item.id === M.state.projectId; });
            if (label) {
                label.textContent = project ? project.name : "no project";
                label.className = project ? "vibe-status ok" : "vibe-status info";
            }
            M.loadHistory();
            M.loadSecurity();
        });
        projBar.innerHTML = "<div style='font-size: var(--id-text-xs);color:var(--text-muted);margin-bottom:6px'>project</div>";
        projBar.appendChild(sel);

        var list = D.el("div", "vibe-list");
        list.id = "vibeDeployList";
        list.innerHTML = '<div class="vibe-empty">Select a project to see deployments.</div>';

        box.appendChild(head);
        box.appendChild(projBar);
        box.appendChild(list);
        return box;
    }

    function commandButton(cls, command, key, fallback) {
        var button = D.el("button", cls);
        button.type = "button";
        if (window.GBIcons) {
            var icon = D.el("span", "vibe-deploy-command-icon");
            icon.innerHTML = window.GBIcons.command(command);
            button.appendChild(icon);
        }
        var label = D.el("span", "", window.gbT ? window.gbT(key, fallback) : fallback);
        label.setAttribute("data-i18n", key);
        button.appendChild(label);
        return button;
    }

    function main() {
        var box = document.createElement("div");
        box.className = "vibe-dialog-main";

        var toolbar = D.el("div", "vibe-dialog-toolbar");
        var label = D.el("span", "vibe-status info", "no project");
        label.id = "vibeDeployLabel";
        var spacer = D.el("span");
        spacer.style.flex = "1";
        var probe = commandButton("vibe-btn", "probe-environment", "vibe-deploy-command-probe", "Probe environment");
        probe.addEventListener("click", M.probeEnv);
        var preview = commandButton("vibe-btn", "preview-app", "vibe-deploy-command-preview", "Preview app");
        preview.addEventListener("click", M.previewApp);
        var promote = commandButton("vibe-btn", "promote-release", "vibe-deploy-command-promote", "Promote test to public");
        promote.title = "Copy the tested release ({slug}-test) to the public site ({slug})";
        promote.addEventListener("click", M.promoteSite);
        var deployBtn = commandButton("vibe-btn primary", "deploy-pipeline", "vibe-deploy-command-pipeline", "Deploy pipeline");
        deployBtn.addEventListener("click", M.deployPipeline);
        toolbar.appendChild(label);
        toolbar.appendChild(spacer);
        toolbar.appendChild(probe);
        toolbar.appendChild(promote);
        toolbar.appendChild(preview);
        toolbar.appendChild(deployBtn);

        var grid = D.el("div", "vibe-grid");
        grid.id = "vibeDeployMain";
        grid.innerHTML = '<div class="vibe-empty">Pick a project. Deploy runs the intents→build→test→' +
            "publish pipeline (fully automated) on the backend.</div>";

        var secBox = D.el("div", "vibe-card");
        secBox.style.margin = "12px 0 0";
        var secHead = D.el("div", "vibe-dialog-title");
        secHead.setAttribute("data-i18n", "vibe-deploy-command-security");
        secHead.textContent = window.gbT ? window.gbT("vibe-deploy-command-security", "App security") : "App security";
        secHead.style.padding = "10px";
        var secHint = D.el("div");
        secHint.style.cssText = "font-size: var(--id-text-xs);color:var(--text-muted);padding:0 10px 8px;";
        secHint.textContent = "Who can open each domain. Public = anyone · Account = any signed-in user · Allowlist = only listed emails (JWT gate via Caddy).";
        var secBody = D.el("div");
        secBody.id = "vibeSecurityBody";
        secBody.innerHTML = '<div class="vibe-empty">Pick a project to manage its domains.</div>';
        secBox.appendChild(secHead);
        secBox.appendChild(secHint);
        secBox.appendChild(secBody);

        box.appendChild(toolbar);
        box.appendChild(grid);
        box.appendChild(secBox);
        return box;
    }

    M.sidebar = sidebar;
    M.main = main;
})(window.VibeDialogs);
