(function () {
    "use strict";

    var KINDS = [
        { id: "bot", name: "Bot", sub: "Conversational bot (BASIC)", project_type: "bot" },
        { id: "website", name: "Website", sub: "Static site, Caddy-served", project_type: "website" },
        { id: "apps", name: "Apps", sub: "Node, Python or Rust app in a development VM", subKey: "vibe-new-app-runtime", project_type: "apps" }
    ];
    var TIERS = ["small", "medium", "large"];
    var SOURCE_CONTROLS = [
        { id: "internal", name: "Internal", sub: "Platform source control (Forgejo), per-deploy branches + dev→prod" },
        { id: "github", name: "GitHub URL", sub: "Clone an external GitHub repository into the workspace" },
        { id: "import", name: "Import", sub: "Import an existing repository into internal Git and start work" }
    ];
    var FRAMEWORKS = {
        website: ["htmx"],
        apps: ["node", "python", "rust"]
    };

    var state = {
        kind: 0, tier: 0, source: 0, name: "", desc: "", cloneUrl: "", publishRoot: "", shallowClone: false,
        packageDir: "", startCommand: "", creating: false,
        framework: "", frameworks: {}, frameworkNotice: ""
    };

    var CREATE_ENV = "development";

    function esc(s) {
        var d = document.createElement("div");
        d.textContent = s == null ? "" : String(s);
        return d.innerHTML;
    }

    function npText(key, fallback, params) {
        var value = typeof window.gbT === "function"
            ? window.gbT(key, fallback, params || {})
            : fallback;
        if (value == null) value = fallback;
        var text = String(value);
        Object.keys(params || {}).forEach(function (name) {
            var pattern = new RegExp("\\{\\s*\\$?\\s*" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
            text = text.replace(pattern, String(params[name] == null ? "" : params[name]));
        });
        return text;
    }

    function publishGuidanceText() {
        var guidance = window.VibePublishGuidance;
        if (guidance && typeof guidance.summary === "function") return guidance.summary("website");
        return "Static website publish limits: 256 MiB total, 4,000 files, " +
            "25 MiB per file (the generalbots.org websites fit these limits). " +
            "If a site exceeds a limit, trim the largest files/directories, " +
            "set Publish directory to the static root (for example site), or " +
            "offload large media to object storage/CDN, reference its URL in the " +
            "site, and remove it from the published directory (git-backed repos " +
            "can also mark large assets export-ignore in .gitattributes). Only " +
            "files under Publish directory are published; rejection errors list " +
            "actual bytes/files and the largest directories and files.";
    }

    function frameworkList() {
        var kind = KINDS[state.kind];
        return (kind && FRAMEWORKS[kind.id]) || [];
    }

    function syncFramework() {
        var list = frameworkList();
        if (!list.length) {
            state.framework = "";
            return list;
        }
        if (!state.frameworks) state.frameworks = {};
        var kind = KINDS[state.kind];
        var remembered = state.frameworks[kind.id];
        if (remembered && list.indexOf(remembered) >= 0) state.framework = remembered;
        else if (list.indexOf(state.framework) < 0) state.framework = list[0];
        state.frameworks[kind.id] = state.framework;
        return list;
    }

    function displayRuntime(value) {
        var text = String(value || "");
        return text ? text.charAt(0).toUpperCase() + text.slice(1) : text;
    }

    function runtimeLabel() {
        var kind = KINDS[state.kind];
        if (frameworkList().length) return state.framework;
        return kind && kind.id === "bot" ? "BASIC" : (kind ? kind.id : "");
    }

    function kindHtml() {
        return KINDS.map(function (k, i) {
            var description = k.subKey ? npText(k.subKey, k.sub) : k.sub;
            return '<button type="button" class="vibe-np-kind"' +
                (i === state.kind ? ' data-active="1"' : "") +
                ' data-kind="' + i + '">' +
                '<span class="vibe-np-kind-name">' + esc(k.name) + "</span>" +
                '<span class="vibe-np-kind-sub">' + esc(description) + "</span></button>";
        }).join("");
    }

    function optionHtml(items, key) {
        return items.map(function (item, i) {
            return '<label class="vibe-np-opt' + (i === state[key] ? " active" : "") + '">' +
                '<input type="radio" name="vnp-' + key + '" value="' + item + '"' +
                (i === state[key] ? " checked" : "") + "> " + item +
                "</label>";
        }).join("");
    }

    function sourceHtml() {
        return SOURCE_CONTROLS.map(function (s, i) {
            return '<label class="vibe-np-opt' + (i === state.source ? " active" : "") + '" title="' +
                esc(s.sub) + '">' +
                '<input type="radio" name="vnp-source" value="' + s.id + '"' +
                (i === state.source ? " checked" : "") + "> " + esc(s.name) +
                "</label>";
        }).join("");
    }

    function cloneUrlHtml() {
        var current = SOURCE_CONTROLS[state.source];
        if (!current || (current.id !== "github" && current.id !== "import")) {
            return "";
        }
        var label = current.id === "import"
            ? "Repository URL to import (cloned, then pushed into internal Git)"
            : "GitHub repository URL";
        return '<label class="vibe-np-label" for="vnpCloneUrl">' + esc(label) + '</label>' +
            '<input type="url" id="vnpCloneUrl" class="vibe-np-input" placeholder="https://github.com/owner/repo.git"' +
            ' value="' + esc(state.cloneUrl || "") + '">' +
            '<label class="vibe-np-hint" for="vnpShallow" style="display:flex;align-items:center;gap:6px;cursor:pointer;">' +
            '<input type="checkbox" id="vnpShallow"' + (state.shallowClone ? " checked" : "") + '> ' +
            esc(npText("vibe-np-shallow-label", "Shallow clone (depth 1 — faster for large repositories)")) +
            "</label>";
    }

    function websiteRevisionHintHtml(kind) {
        if (!kind || kind.id !== "website") return "";
        return '<div class="vibe-np-hint" id="vnpWebsiteRevisionHint" role="note">' +
            esc(npText("vibe-np-website-committed-head",
                "Run and Deploy publish the latest committed revision. Commit your edits first.")) +
            "</div>";
    }

    function focusRestore(selector, scrollY) {
        if (typeof window === "undefined") return;
        if (typeof window.scrollTo === "function") window.scrollTo(window.scrollX || 0, scrollY || 0);
        else if (typeof window.scrollY === "number") window.scrollY = scrollY || 0;
        if (!selector) return;
        try {
            var target = document.querySelector(selector);
            if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
        } catch (e) { /* focus restoration is best effort */ }
    }

    function render(focusSelector) {
        var el = document.getElementById("vibeNewProjectModal");
        if (!el) return;
        var scrollY = typeof window !== "undefined" && typeof window.scrollY === "number" ? window.scrollY : 0;
        var kind = KINDS[state.kind];
        var frameworks = syncFramework();
        var frameworkOptions = frameworks.map(function (f) {
            return '<option value="' + esc(f) + '"' + (f === state.framework ? " selected" : "") + '>' + esc(f) + "</option>";
        }).join("");
        var runtimeKey = frameworkList().length ? "vibe-np-runtime-summary" : "vibe-np-runtime-summary-plain";
        var runtimeSummary = npText(runtimeKey, "Selected runtime: { $runtime }", { runtime: runtimeLabel() });
        var noticeText = state.frameworkNotice
            ? '<div class="vibe-np-hint vibe-np-runtime-notice" id="vnpRuntimeNotice" role="status" aria-live="polite">' + esc(state.frameworkNotice) + "</div>"
            : "";
        el.innerHTML =
            '<div class="vibe-np-overlay">' +
            '<div class="vibe-np-dialog">' +
            '<div class="vibe-np-head"><span>New Project</span>' +
            '<button type="button" class="vibe-np-close" onclick="window.VibeNewProject.close()">&times;</button></div>' +
            '<div class="vibe-np-body">' +
            '<label class="vibe-np-label">Name</label>' +
            '<input type="text" id="vnpName" class="vibe-np-input" placeholder="e.g. my-project" value="' + esc(state.name) + '">' +
            '<label class="vibe-np-label">What do you want to build?</label>' +
            '<textarea id="vnpDesc" class="vibe-np-input vibe-np-desc" rows="3" placeholder="e.g. an invoice generator that reads CSV and emails PDFs — the AI scaffolds the starter code from this">' + esc(state.desc) + '</textarea>' +
            '<label class="vibe-np-label">Kind</label>' +
            '<div class="vibe-np-kinds">' + kindHtml() + "</div>" +
            '<label class="vibe-np-label">Source control</label>' +
            '<div class="vibe-np-opts">' + sourceHtml() + "</div>" +
            cloneUrlHtml() +
            websiteRevisionHintHtml(kind) +
            '<label class="vibe-np-label" for="vnpPublishRoot">' + esc(npText("vibe-publish-root-label", "Publish directory")) + "</label>" +
            '<input type="text" id="vnpPublishRoot" class="vibe-np-input" placeholder="' + esc(npText("vibe-publish-root-placeholder", "e.g. site")) + '" value="' + esc(state.publishRoot || "") + '">' +
            '<div class="vibe-np-hint">' + esc(npText("vibe-publish-root-hint", "Folder that contains index.html (or app.py). Leave empty to publish from the repository root.")) + "</div>" +
            (kind.id === "website" ?
                '<div class="vibe-publish-guidance" id="vnpPublishGuidance" role="note">' + esc(publishGuidanceText()) + "</div>"
                : "") +
            '<label class="vibe-np-label">Env tier</label>' +
            '<div class="vibe-np-opts">' + optionHtml(TIERS, "tier") + "</div>" +
            (FRAMEWORKS[kind.id] ?
                '<label class="vibe-np-label" for="vnpFramework">Framework</label>' +
                '<select id="vnpFramework" class="vibe-np-input">' + frameworkOptions + "</select>"
                : "") +
            (kind.id === "apps" ?
                '<label class="vibe-np-label" for="vnpPackageDir">' + esc(npText("vibe-np-dir-label", "Crate/package directory (optional)")) + "</label>" +
                '<input type="text" id="vnpPackageDir" class="vibe-np-input" placeholder="' + esc(npText("vibe-np-dir-placeholder", "e.g. apps/rust-starter")) + '" value="' + esc(state.packageDir || "") + '">' +
                '<label class="vibe-np-label" for="vnpStartCommand">' + esc(npText("vibe-np-start-label", "Start command override (optional)")) + "</label>" +
                '<input type="text" id="vnpStartCommand" class="vibe-np-input" placeholder="' + esc(npText("vibe-np-start-placeholder", "e.g. cargo run --release")) + '" value="' + esc(state.startCommand || "") + '">'
                : "") +
            noticeText +
            '<div class="vibe-np-hint" id="vnpRuntimeSummary">' + esc(runtimeSummary) + "</div>" +
            '<div class="vibe-np-hint">Created in <b>development</b> — Run tests it here; the <b>Deploy</b> button publishes to production.</div>' +
            '<div class="vibe-np-err" id="vnpErr" tabindex="-1" role="alert" aria-live="assertive"></div>' +
            "</div>" +
            '<div class="vibe-np-foot">' +
            '<button type="button" class="vibe-np-cancel" onclick="window.VibeNewProject.close()">Cancel</button>' +
            '<button type="button" class="vibe-np-create" id="vnpCreateBtn"' + (state.creating ? ' disabled aria-busy="true"' : '') + '>Create project</button>' +
            "</div></div></div>";

        var kinds = el.querySelectorAll(".vibe-np-kind");
        kinds.forEach(function (btn) {
            btn.addEventListener("click", function () {
                var prev = KINDS[state.kind];
                var prevList = (prev && FRAMEWORKS[prev.id]) || [];
                var prevRuntime = state.framework;
                state.kind = parseInt(this.dataset.kind, 10);
                var next = KINDS[state.kind];
                var nextList = FRAMEWORKS[next.id] || [];
                state.frameworkNotice = "";
                if (prevList.length && prevRuntime && nextList.indexOf(prevRuntime) < 0) {
                    var nextRuntime = (state.frameworks && state.frameworks[next.id]) || nextList[0] || "";
                    state.frameworkNotice = npText("vibe-np-runtime-changed",
                        "{from} is not available for {kind}; runtime set to {to}. Returning to {previous} restores {from}.",
                        { from: displayRuntime(prevRuntime), kind: next.name, to: nextRuntime, previous: prev.name });
                }
                render('.vibe-np-kind[data-kind="' + state.kind + '"]');
            });
        });
        var tierInputs = el.querySelectorAll('input[name="vnp-tier"]');
        tierInputs.forEach(function (input) {
            input.addEventListener("change", function () {
                state.tier = TIERS.indexOf(this.value);
                render('input[name="vnp-tier"][value="' + this.value + '"]');
            });
        });
        var sourceInputs = el.querySelectorAll('input[name="vnp-source"]');
        sourceInputs.forEach(function (input) {
            input.addEventListener("change", function () {
                var value = this.value;
                state.source = SOURCE_CONTROLS.findIndex(function (s) { return s.id === value; });
                render('input[name="vnp-source"][value="' + value + '"]');
            });
        });
        var frameworkSelect = document.getElementById("vnpFramework");
        if (frameworkSelect) {
            frameworkSelect.addEventListener("change", function () {
                state.framework = this.value;
                if (!state.frameworks) state.frameworks = {};
                state.frameworks[kind.id] = state.framework;
                var summary = document.getElementById("vnpRuntimeSummary");
                if (summary) {
                    summary.textContent = npText(runtimeKey, "Selected runtime: { $runtime }", { runtime: runtimeLabel() });
                }
            });
        }
        var cloneUrlInput = document.getElementById("vnpCloneUrl");
        if (cloneUrlInput) {
            cloneUrlInput.addEventListener("input", function () {
                state.cloneUrl = this.value;
            });
        }
        var shallowInput = document.getElementById("vnpShallow");
        if (shallowInput) {
            shallowInput.addEventListener("change", function () {
                state.shallowClone = !!this.checked;
            });
        }
        var publishRootInput = document.getElementById("vnpPublishRoot");
        if (publishRootInput) {
            publishRootInput.addEventListener("input", function () {
                state.publishRoot = this.value;
            });
        }
        var packageDirInput = document.getElementById("vnpPackageDir");
        if (packageDirInput) {
            packageDirInput.addEventListener("input", function () {
                state.packageDir = this.value;
            });
        }
        var startCommandInput = document.getElementById("vnpStartCommand");
        if (startCommandInput) {
            startCommandInput.addEventListener("input", function () {
                state.startCommand = this.value;
            });
        }
        var nameInput = document.getElementById("vnpName");
        if (nameInput) {
            nameInput.addEventListener("input", function () {
                state.name = this.value;
            });
        }
        var descInput = document.getElementById("vnpDesc");
        if (descInput) {
            descInput.addEventListener("input", function () {
                state.desc = this.value;
            });
        }
        renderKindActive();
        var create = document.getElementById("vnpCreateBtn");
        if (create) create.addEventListener("click", submitCreate);
        focusRestore(focusSelector, scrollY);
    }

    function renderKindActive() {
        var kinds = document.querySelectorAll(".vibe-np-kind");
        kinds.forEach(function (btn, i) {
            btn.classList.toggle("active", i === state.kind);
        });
    }

    function npStatus(text, kind) {
        var el = document.getElementById("vibeRibbonStatus");
        if (el) {
            el.textContent = text || "";
            el.className = "vibe-ribbon-status" + (kind ? " " + kind : "");
        }
        var state = /creat|run|scaffold|seed/i.test(text || "") ? "running"
            : /fail|error/i.test(text || "") ? "failed"
            : "idle";
        document.dispatchEvent(new CustomEvent("gb:vibe-status", { detail: { status: text, state: state } }));
    }

    async function submitCreate() {
        // #3457 — a retry or double tap after discovery failures must not
        // create the same project twice.
        if (state.creating) return;
        var err = document.getElementById("vnpErr");
        var nameInput = document.getElementById("vnpName");
        var name = nameInput ? nameInput.value.trim() : "";
        if (name) state.name = name;
        var kind = KINDS[state.kind];
        var tier = TIERS[state.tier];
        var env = CREATE_ENV;
        if (!name) {
            if (err) err.textContent = "Project name is required.";
            return;
        }
        syncFramework();
        var frameworkEl = document.getElementById("vnpFramework");
        var frameworkListNow = frameworkList();
        if (frameworkEl && frameworkListNow.length) {
            state.framework = frameworkEl.value || state.framework;
        }
        if (frameworkListNow.length && frameworkListNow.indexOf(state.framework) < 0) {
            if (err) err.textContent = npText("vibe-np-runtime-required", "Choose a supported runtime for this project.");
            return;
        }
        if (err) err.textContent = "";

        var source = SOURCE_CONTROLS[state.source] || SOURCE_CONTROLS[0];
        var cloneUrl = "";
        if (source.id === "github" || source.id === "import") {
            var cloneInput = document.getElementById("vnpCloneUrl");
            cloneUrl = cloneInput ? cloneInput.value.trim() : "";
            if (!cloneUrl) {
                if (err) err.textContent = source.id === "import"
                    ? "A repository URL is required to import into internal Git."
                    : "A GitHub repository URL is required for GitHub source control.";
                return;
            }
        }
        var publishRootEl = document.getElementById("vnpPublishRoot");
        var publishRoot = publishRootEl
            ? publishRootEl.value.trim()
            : String(state.publishRoot || "").trim();
        state.publishRoot = publishRoot;
        var packageDirEl = document.getElementById("vnpPackageDir");
        var packageDir = packageDirEl
            ? packageDirEl.value.trim()
            : String(state.packageDir || "").trim();
        state.packageDir = packageDir;
        var startCommandEl = document.getElementById("vnpStartCommand");
        var startCommand = startCommandEl
            ? startCommandEl.value.trim()
            : String(state.startCommand || "").trim();
        state.startCommand = startCommand;
        state.creating = true;
        var createBtn = document.getElementById("vnpCreateBtn");
        if (createBtn) {
            createBtn.disabled = true;
            createBtn.setAttribute("aria-busy", "true");
        }
        var payload = {
            name: name,
            project_type: kind.project_type,
            environment: env,
            framework: frameworkListNow.length ? state.framework : null,
            source_control: source.id === "internal" ? "git" : source.id,
            clone_url: cloneUrl || null,
            shallow_clone: (source.id === "github" || source.id === "import") ? !!state.shallowClone : null,
            description: (state.desc || "").trim() || null,
            payload: {
                env_tier: tier,
                publish_root: publishRoot || null,
                package_dir: kind.id === "apps" ? (packageDir || null) : null,
                start_command: kind.id === "apps" ? (startCommand || null) : null,
                creator: "vibe-new"
            }
        };
        var intent = payload.description;
        npStatus("CREATING " + name.toUpperCase() + "…", "running");
        try {
            var resp = await vibeAuthFetch("/api/vibe/projects", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload)
            });
            var data = await resp.json();
            if (!resp.ok || !data.success) {
                state.creating = false;
                if (createBtn) {
                    createBtn.disabled = false;
                    createBtn.removeAttribute("aria-busy");
                }
                var failure = npText("vibe-np-create-failed-kept", "Não foi possível criar o projeto. Sua descrição foi mantida.");
                if (data.code === "checkout_failed") {
                    failure = npText("vibe-np-checkout-failed-kept",
                        "The project was kept, but its source checkout failed: { $reason }",
                        { reason: data.error || ("HTTP " + resp.status) });
                    if (typeof loadVibeProjects === "function") loadVibeProjects();
                }
                if (err) {
                    err.textContent = failure + (data.code === "checkout_failed" ? "" : " " + (data.error || "HTTP " + resp.status));
                    err.focus();
                }
                npStatus("CREATE FAILED — " + (data.error || "HTTP " + resp.status), "error");
                if (typeof vibeAddMsg === "function") {
                    vibeAddMsg("system", "⚠️ Project '" + name + "' creation failed: " + (data.error || "HTTP " + resp.status));
                }
                return;
            }
            var canonical = Object.assign({}, data.project || {});
            var canonicalId = canonical.id || canonical.project_id;
            if (!canonicalId) throw new Error("The project response is missing its ID");
            var canonicalName = canonical.name || name;
            canonical.id = canonicalId;
            canonical.project_id = canonicalId;
            canonical.name = canonicalName;
            canonical.project_type = canonical.project_type || kind.project_type;
            canonical.framework = canonical.framework || (frameworkListNow.length ? state.framework : null);
            canonical.environment = canonical.environment || env;
            var previousProjectId = (typeof currentProjectId !== "undefined" && currentProjectId) ||
                window.currentProjectId || "";
            state.creating = false;
            state.name = "";
            state.desc = "";
            state.cloneUrl = "";
            state.shallowClone = false;
            state.publishRoot = "";
            state.packageDir = "";
            state.startCommand = "";
            state.frameworkNotice = "";
            close();
            npStatus("PROJECT " + canonicalName.toUpperCase() + " CREATED", "running");
            window.vibeEnvironment = canonical.environment;
            window.currentEnvironment = canonical.environment;
            window.currentProjectFramework = canonical.framework || "";
            if (window.VibeShell && window.VibeShell.toolbar &&
                typeof window.VibeShell.toolbar.reconcileCreatedProject === "function") {
                window.VibeShell.toolbar.reconcileCreatedProject(canonical);
            }
            if (typeof applyProjectSelection === "function") {
                applyProjectSelection(canonical, true, { source: "create" });
            } else {
                if (typeof currentProject !== "undefined") currentProject = canonicalName;
                if (typeof currentProjectId !== "undefined") currentProjectId = canonicalId;
                window.currentProject = canonicalName;
                window.currentProjectId = canonicalId;
                window.currentProjectKind = String(canonical.project_type || "").toLowerCase();
                window.currentProjectKindProjectId = String(canonicalId);
                window.currentProjectFramework = canonical.framework || "";
                document.dispatchEvent(new CustomEvent("gb:vibe-project", {
                    detail: {
                        project: canonicalName,
                        id: canonicalId,
                        project_type: String(canonical.project_type || "").toLowerCase(),
                        environment: canonical.environment || "",
                        framework: canonical.framework || "",
                        botId: canonical.bot_id || "",
                        previousId: previousProjectId,
                        source: "create"
                    }
                }));
            }
            document.dispatchEvent(new CustomEvent("gb:vibe-project-created", {
                detail: {
                    project: canonicalName,
                    id: canonicalId,
                    project_type: canonical.project_type,
                    environment: canonical.environment,
                    framework: canonical.framework
                }
            }));
            if (typeof vibeAddMsg === "function") {
                vibeAddMsg("system", "Project '" + canonicalName + "' (" + kind.name + ", " + tier + ") created.");
            }
            if (intent && source.id === "internal" && window.VibeRun && typeof window.VibeRun.start === "function") {
                npStatus("STARTING RUN FOR " + canonicalName.toUpperCase() + "…", "running");
                var continuation = intent + "\nReview the starter files already created for this brief. Keep working parts and implement only what remains.";
                window.VibeRun.start(continuation).then(function () {
                    npStatus("RUN STARTED — " + canonicalName.toUpperCase(), "running");
                }).catch(function () {
                    npStatus("RUN FAILED TO START — " + canonicalName.toUpperCase(), "error");
                });
            } else {
                npStatus("PROJECT " + canonicalName.toUpperCase() + " READY", "idle");
            }
        } catch (e) {
            state.creating = false;
            if (createBtn) {
                createBtn.disabled = false;
                createBtn.removeAttribute("aria-busy");
            }
            if (err) {
                err.textContent = npText("vibe-np-create-failed-kept", "Não foi possível criar o projeto. Sua descrição foi mantida.") + " " + e.message;
                err.focus();
            }
            npStatus("CREATE FAILED — " + e.message, "error");
            if (typeof vibeAddMsg === "function") {
                vibeAddMsg("system", "⚠️ Project '" + name + "' creation failed: " + e.message);
            }
        }
    }



    function close() {
        var el = document.getElementById("vibeNewProjectModal");
        if (el) el.style.display = "none";
        var wm = window.WindowManager;
        if (wm && wm.getWindow("vibe-newproject")) wm.close("vibe-newproject");
    }

    function open() {
        var el = document.getElementById("vibeNewProjectModal");
        if (!el) return;
        if (window.VibeWindows) window.VibeWindows.openNewProject();
        var wm = window.WindowManager;
        if (wm && !/[?&]isolated=1/.test(window.location.search)) {
            el.style.display = "flex";
            render();
            wm.focusWindow("vibe-newproject");
            return;
        }
        el.style.display = "flex";
        render();
    }

    window.VibeNewProject = { open: open, close: close, submit: submitCreate };
})();
