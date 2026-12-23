
"use strict";


var _projectInfoTarget = null;

function projectInfoT(key, fallback, params) {
    try {
        if (typeof window.gbT === "function") {
            var value = window.gbT(key, fallback, params);
            if (value != null && value !== "") return value;
        }
    } catch (error) { /* fall back to bundled copy */ }
    return fallback == null ? key : String(fallback);
}

function projectInfoNumber(n) {
    var value = Number(n || 0);
    try {
        if (typeof window.gbFormatNumber === "function") return window.gbFormatNumber(value, {}, "en-US");
        return value.toLocaleString ? value.toLocaleString("en-US") : String(value);
    } catch (error) {
        return String(value);
    }
}

function projectInfoDateTime(value) {
    var date = value instanceof Date ? value : new Date(value);
    if (isNaN(date.getTime())) return "—";
    try {
        if (typeof window.gbFormatDateTime === "function") return window.gbFormatDateTime(date);
        return date.toLocaleString();
    } catch (error) {
        return date.toISOString();
    }
}

function projectInfoPublishGuidance(p) {
    var kind = String((p && p.project_type) || "website").toLowerCase();
    var guidance = window.VibePublishGuidance;
    if (guidance && typeof guidance.summary === "function") return guidance.summary(kind === "website" ? "website" : kind);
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

function fmtTokens(n) {
    return projectInfoNumber(n);
}

function projectInfoHtml(p) {
    var id = p.project_id || p.id;
    var name = p.name || "Unnamed project";
    var rows = [
        ["Name", name],
        ["ID", String(id || "")],
        ["Type", p.project_type || "—"],
        ["Environment", p.environment || "—"],
        ["Repository", p.repository || "—"],
        ["Framework", p.framework || "—"],
        ["Status", p.status || "—"],
        ["Created", p.created_at ? projectInfoDateTime(p.created_at) : "—"],
        ["Updated", p.updated_at ? projectInfoDateTime(p.updated_at) : "—"],
    ];
    var limits = p.limits || {};
    var payload = (p.payload && typeof p.payload === "object" && !Array.isArray(p.payload)) ? p.payload : {};
    if (payload.checkout_failure && payload.checkout_failure.message) {
        rows.push([
            projectInfoT("vibe-projects-checkout-error", "Checkout error"),
            String(payload.checkout_failure.message)
        ]);
    }
    var publishRoot = payload.publish_root || "";
    return (
        '<div style="padding:14px 16px;font-size: var(--id-text-xs);color:var(--text,var(--id-gray-100));min-width:360px;max-width:520px">' +
        '<div style="font-weight:800;font-size: var(--id-text-xs);margin-bottom:10px;border-bottom:1px solid var(--border,var(--id-ink));padding-bottom:8px"><span style="display:inline-flex;vertical-align:-2px;margin-right:5px" aria-hidden="true"><svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg></span>' +
        esc(name) +
        "</div>" +
        '<div id="vibe-pi-tokens" style="margin-bottom:4px">' +
        '<div style="display:flex;justify-content:space-between;gap:16px;padding:4px 0;border-bottom:1px solid var(--border,var(--id-ink))">' +
        '<span style="color:var(--text-muted,#999)">Total tokens</span><b id="vibe-pi-total">…</b></div>' +
        '<div style="display:flex;justify-content:space-between;gap:16px;padding:4px 0;border-bottom:1px solid var(--border,var(--id-ink))">' +
        '<span style="color:var(--text-muted,#999)">' + projectInfoT("vibe-project-run-count", "Run count") + '</span><b id="vibe-pi-run-count">…</b></div>' +
        '<div style="display:flex;justify-content:space-between;gap:16px;padding:4px 0;border-bottom:1px solid var(--border,var(--id-ink))">' +
        '<span style="color:var(--text-muted,#999)">Input tokens</span><b id="vibe-pi-input">…</b></div>' +
        '<div style="display:flex;justify-content:space-between;gap:16px;padding:4px 0;border-bottom:1px solid var(--border,var(--id-ink))">' +
        '<span style="color:var(--text-muted,#999)">Output tokens</span><b id="vibe-pi-output">…</b></div>' +
        "</div>" +
        rows
            .map(function (r) {
                return (
                    '<div style="display:flex;justify-content:space-between;gap:16px;padding:4px 0;border-bottom:1px solid var(--border,var(--id-ink))">' +
                    '<span style="color:var(--text-muted,#999)">' +
                    esc(r[0]) +
                    "</span><b>" +
                    esc(r[1]) +
                    "</b></div>"
                );
            })
            .join("") +
        '<div class="vibe-project-limits">' +
        '<b>' + projectInfoT("vibe-runtime-limits", "Runtime limits") + '</b>' +
        '<label>' + projectInfoT("vibe-limit-timeout", "Run timeout (seconds)") + ' <input type="number" min="1" max="3600" id="vibe-limit-timeout" value="' + esc(limits.run_timeout_secs == null ? 600 : limits.run_timeout_secs) + '"></label>' +
        '<label>' + projectInfoT("vibe-limit-cost", "Fallback cost per 1M tokens (USD)") + ' <input type="number" min="0" step="0.01" id="vibe-limit-cost" value="' + esc(limits.llm_cost_per_1m_tokens == null ? 0 : limits.llm_cost_per_1m_tokens) + '"></label>' +
        '<button type="button" class="vibe-btn" data-pi-save-limits="' + esc(id) + '">' + projectInfoT("vibe-limits-save", "Save limits") + '</button>' +
        '<span id="vibe-limit-status" role="status" aria-live="polite"></span></div>' +
        '<div class="vibe-project-limits">' +
        '<label for="vibe-publish-root">' + projectInfoT("vibe-publish-root-label", "Publish directory") + '</label>' +
        '<input type="text" id="vibe-publish-root" placeholder="' + esc(projectInfoT("vibe-publish-root-placeholder", "e.g. site")) + '" value="' + esc(publishRoot) + '">' +
        '<div style="color:var(--text-muted,#999)">' + projectInfoT("vibe-publish-root-hint", "Folder that contains index.html (or app.py). Leave empty to publish from the repository root.") + '</div>' +
        '<div class="vibe-publish-guidance" id="vibePublishGuidance" role="note">' + esc(projectInfoPublishGuidance(p)) + '</div>' +
        '<button type="button" class="vibe-btn" data-pi-save-publish-root="' + esc(id) + '">' + projectInfoT("vibe-publish-root-save", "Save publish directory") + '</button>' +
        '<span id="vibe-publish-root-status" role="status" aria-live="polite"></span></div>' +
        '<div id="vibe-pi-history" style="margin-top:10px">' +
        '<div style="font-weight:800;font-size: var(--id-text-xs);margin-bottom:6px">🗂 Run history</div>' +
        '<div id="vibe-pi-runs" style="max-height:180px;overflow-y:auto;border:1px solid var(--border,var(--id-ink));border-radius:6px">' +
        '<div class="vibe-empty" style="padding:10px">Loading history…</div></div></div>' +
        '<div id="vibe-pi-limit" class="vibe-empty" style="padding:6px 0" role="status" aria-live="polite" hidden></div>' +
        '<div style="display:flex;gap:8px;margin-top:14px;justify-content:flex-end">' +
        '<button type="button" class="vibe-btn" data-pi-close>Close</button>' +
        '<button type="button" class="vibe-btn" style="background:var(--id-danger-icon);border-color:var(--id-danger-icon);color:var(--id-surface-solid)" data-pi-delete="' +
        esc(id) +
        '">Delete project</button>' +
        "</div></div>"
    );
}

function loadProjectInfoStats(p) {
    var id = (p && (p.project_id || p.id)) || "";
    if (!id || typeof vibeAuthFetch !== "function") return;
    vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(id) + "/history")
        .then(function (r) {
            if (!r.ok) throw new Error("history failed");
            return r.json();
        })
        .then(function (data) {
            function setText(elId, text) {
                var el = document.getElementById(elId);
                if (el) el.textContent = text;
            }
            var totals = (data && data.totals) || {};
            setText("vibe-pi-total", fmtTokens(totals.tokens));
            setText("vibe-pi-run-count", fmtTokens(data && data.run_count));
            setText("vibe-pi-input", fmtTokens(totals.input_tokens));
            setText("vibe-pi-output", fmtTokens(totals.output_tokens));
            var runs = (data && data.runs) || [];
            var totalRuns = Number((data && data.run_count) || 0);
            var limit = document.getElementById("vibe-pi-limit");
            if (limit) {
                if (totalRuns > runs.length) {
                    limit.textContent = projectInfoT(
                        "vibe-project-history-limited",
                        "Showing the latest {shown} of {total} runs. Totals include all runs.",
                        { shown: fmtTokens(runs.length), total: fmtTokens(totalRuns) }
                    );
                    limit.hidden = false;
                } else {
                    limit.textContent = "";
                    limit.hidden = true;
                }
            }
            var box = document.getElementById("vibe-pi-runs");
            if (!box) return;
            if (!runs.length) {
                box.innerHTML = '<div class="vibe-empty" style="padding:10px">No runs yet — start a Run or Chat with the agent.</div>';
                return;
            }
            box.innerHTML = runs.map(function (r) {
                var when = r.created_at ? projectInfoDateTime(r.created_at) : "";
                var dur = "";
                if (r.created_at && r.completed_at) {
                    var ms = new Date(r.completed_at) - new Date(r.created_at);
                    if (ms >= 0) dur = " · " + Math.round(ms / 1000) + "s";
                }
                var tok = fmtTokens(r.tokens && r.tokens.tokens);
                var mode = r.pipeline_mode ? " [" + esc(r.pipeline_mode) + "]" : "";
                var err = r.error ? ' <span style="color:#f87171;word-break:break-word" title="' + esc(String(r.error)) + '">' + esc(String(r.error)) + "</span>" : "";
                return (
                    '<div style="padding:6px 8px;border-bottom:1px solid var(--border,var(--id-ink))">' +
                    '<div style="display:flex;justify-content:space-between;gap:10px"><b>' +
                    esc(String(r.state || "")) +
                    '</b><span style="color:var(--text-muted,var(--id-muted));white-space:nowrap">' +
                    esc(tok) +
                    " tok" +
                    dur +
                    "</span></div>" +
                    '<div style="color:var(--text-muted,#bbb);word-break:break-word;margin-top:2px">' +
                    esc(String(r.intent || "")) +
                    mode +
                    err +
                    "</div></div>"
                );
            }).join("");
        })
        .catch(function () {
            var box = document.getElementById("vibe-pi-runs");
            if (box) box.innerHTML = '<div class="vibe-empty" style="padding:10px">History unavailable.</div>';
            var limit = document.getElementById("vibe-pi-limit");
            if (limit) { limit.textContent = ""; limit.hidden = true; }
            ["vibe-pi-total", "vibe-pi-run-count", "vibe-pi-input", "vibe-pi-output"].forEach(function (elId) {
                var el = document.getElementById(elId);
                if (el) el.textContent = "—";
            });
        });
}

function renderProjectInfoHost(host, p, closeFn) {
    if (!host) return false;
    host.innerHTML = projectInfoHtml(p);
    loadProjectInfoStats(p);
    var close = host.querySelector("[data-pi-close]");
    if (close) close.addEventListener("click", closeFn || noop);
    var del = host.querySelector("[data-pi-delete]");
    if (del) del.addEventListener("click", function () {
        deleteProject(p);
        (closeFn || noop)();
    });
    var saveLimits = host.querySelector("[data-pi-save-limits]");
    if (saveLimits) saveLimits.addEventListener("click", function () {
        var values = {
            run_timeout_secs: Number(host.querySelector("#vibe-limit-timeout").value),
            llm_cost_per_1m_tokens: Number(host.querySelector("#vibe-limit-cost").value)
        };
        var status = host.querySelector("#vibe-limit-status");
        saveLimits.disabled = true;
        vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(p.id || p.project_id) , {
            method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ limits: values })
        }).then(function (r) { return r.json(); }).then(function (data) {
            if (!data || !data.success) throw new Error((data && data.error) || "Could not save limits");
            p.limits = values;
            if (status) status.textContent = projectInfoT("vibe-limits-saved", "Saved");
        }).catch(function (e) { if (status) status.textContent = e.message || projectInfoT("vibe-limits-save-failed", "Save failed"); })
          .finally(function () { saveLimits.disabled = false; });
    });
    var savePublishRoot = host.querySelector("[data-pi-save-publish-root]");
    if (savePublishRoot) savePublishRoot.addEventListener("click", function () {
        var input = host.querySelector("#vibe-publish-root");
        var value = input ? String(input.value || "").trim() : "";
        var status = host.querySelector("#vibe-publish-root-status");
        savePublishRoot.disabled = true;
        if (status) status.textContent = "";
        vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(p.id || p.project_id), {
            method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ publish_root: value })
        }).then(function (r) { return r.json(); }).then(function (data) {
            if (!data || !data.success) throw new Error((data && data.error) || projectInfoT("vibe-publish-root-save-failed", "Could not save publish directory"));
            var updated = (data.project && data.project.payload && typeof data.project.payload === "object") ? data.project.payload : {};
            if (value) updated.publish_root = value;
            else delete updated.publish_root;
            p.payload = updated;
            if (status) status.textContent = projectInfoT("vibe-publish-root-saved", "Publish directory saved.");
        }).catch(function (e) {
            if (status) status.textContent = (e && e.message) || projectInfoT("vibe-publish-root-save-failed", "Could not save publish directory");
        }).finally(function () { savePublishRoot.disabled = false; });
    });
    return true;
}

function noop() {}

function projectInfoTarget(p) {
    if (p) return p;
    var id =
        (typeof window.currentProjectId !== "undefined" && window.currentProjectId) ||
        (function () {
            try {
                return (
                    sessionStorage.getItem("gb-vibe-project-id") ||
                    localStorage.getItem("gb-vibe-project-id") ||
                    null
                );
            } catch (e) {
                return null;
            }
        })();
    if (!id) return null;
    return {
        id: id,
        name: window.currentProject || String(id),
        project_type: window.currentProjectKind || "",
    };
}

function showProjectInfo(p) {
    var target = projectInfoTarget(p);
    if (!target) return;
    _projectInfoTarget = target;
    var wm = window.WindowManager;
    if (wm && typeof wm.openToolWindowBody === "function") {
        var wmBody = wm.openToolWindowBody("vibe-tool-project", "Project Info", {
            ownerId: "vibe",
            top: 16,
        });
        if (wmBody) {
            wmBody.innerHTML = "";
            var wrap = document.createElement("div");
            wrap.className = "vibe-dialog vibe-dialog-toolwindow";
            wmBody.appendChild(wrap);
            var closeWm = function () {
                if (wm && typeof wm.close === "function") wm.close("vibe-tool-project");
            };
            renderProjectInfoHost(wrap, target, closeWm);
            if (typeof wm.focusWindow === "function") wm.focusWindow("vibe-tool-project");
            return;
        }
    }
    var float = document.createElement("div");
    float.className = "vibe-dialog vibe-dialog-float vibe-dialog-host-project";
    float.style.cssText =
        "position:fixed;top:16px;left:50%;transform:translateX(-50%);z-index:var(--z-system);background:var(--gb-surface,var(--id-ink));" +
        "border:1px solid var(--gb-border,var(--id-ink));border-radius: var(--id-radius-sm);box-shadow:0 12px 40px color-mix(in srgb, var(--id-ink) 40%, transparent);";
    renderProjectInfoHost(float, target, function () { float.remove(); });
    document.body.appendChild(float);
}

function registerProjectInfoDialog() {
    if (!window.VibeDialogs || !window.VibeDialogs.register) return false;
    window.VibeDialogs.register("project", {
        build: function (body, apiCtx) {
            var p =
                _projectInfoTarget ||
                projectInfoTarget(null);
            if (!p) {
                body.innerHTML = '<div class="vibe-empty">No project selected.</div>';
                return;
            }
            renderProjectInfoHost(body, p, apiCtx && typeof apiCtx.close === "function" ? apiCtx.close : null);
        },
    });
    return true;
}
(function () {
    var tries = 0;
    function tryRegister() {
        if (registerProjectInfoDialog()) return;
        if (++tries < 50) setTimeout(tryRegister, 100);
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", tryRegister);
    } else {
        tryRegister();
    }
})();
