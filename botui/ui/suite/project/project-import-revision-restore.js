"use strict";
/* P07 — restore the snapshot captured before an applied revision as a new
 * audited action. Kept separate from project-import-revision.js to respect the
 * per-file size budget. */
(function () {
    function t(key, fallback, params) {
        var text = typeof projectT === "function" ? projectT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof text === "string") {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    async function restoreRevision(projectId, rollbackId, baseRevision) {
        if (!projectId || !rollbackId || typeof fetch !== "function") return;
        try {
            var headers = typeof projectCsrfHeaders === "function" ? projectCsrfHeaders() : {};
            headers["Content-Type"] = "application/json";
            var resp = await fetch(
                "/api/projects/" + encodeURIComponent(projectId) + "/revisions/" +
                encodeURIComponent(rollbackId) + "/restore",
                {
                    method: "POST",
                    headers: headers,
                    body: JSON.stringify({ base_revision: baseRevision })
                }
            );
            var result = await resp.json().catch(function () { return {}; });
            if (!resp.ok) {
                var message = result.error || result.message || ("HTTP " + resp.status);
                if (result.code === "revision_conflict" && typeof projectConflictMessage === "function") {
                    message = projectConflictMessage(result);
                }
                throw new Error(message);
            }
            if (typeof hideProjectImportNotice === "function") hideProjectImportNotice();
            if (typeof loadProjectList === "function") loadProjectList();
            if (typeof selectProject === "function") selectProject(projectId);
            if (typeof showProjectImportNotice === "function") {
                showProjectImportNotice(
                    t("project-import-restored", "Prior revision restored as revision {revision}.", { revision: result.revision || "" }),
                    [], "success"
                );
            }
        } catch (error) {
            if (typeof showProjectImportNotice === "function") {
                showProjectImportNotice(error && error.message ? error.message : String(error), [], "error");
            }
        }
    }

    window.ProjectImportRevisionRestore = { restore: restoreRevision };
})();
