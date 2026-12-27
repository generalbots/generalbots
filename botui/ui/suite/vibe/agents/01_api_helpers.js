
"use strict";


/*
 * #3457 — a failed call must never look like an empty account.
 *
 * Before, the HTTP status was dropped: a 401/403/503 body without a
 * `success` flag (or non-JSON HTML) was parsed into `{}` and every caller
 * read `projects || []` as "this account has no projects". The normalized
 * failure below keeps the status, says whether signing in helps, and never
 * carries a `projects` array, so callers can distinguish
 *   empty (HTTP 200 + projects: [])  from  failed (everything else).
 */
function vibeApiFailure(status, message, extra) {
    var failure = Object.assign({
        success: false,
        error: message || ("HTTP " + status),
        http_status: status || 0,
        auth_required: status === 401,
    }, extra || {});
    return failure;
}

function vibeApi(path, options) {
    options = Object.assign({ credentials: "same-origin" }, options || {});
    options.headers = Object.assign({}, options.headers || {});
    if (options.body && typeof options.body !== "string") {
        options.headers["Content-Type"] = "application/json";
        options.body = JSON.stringify(options.body);
    }
    var call = null;
    if (typeof vibeAuthFetch === "function") {
        call = function (pathArg, opts) { return vibeAuthFetch(pathArg, opts); };
    } else if (typeof fetch === "function") {
        call = function (pathArg, opts) { return fetch(pathArg, opts); };
    }
    if (!call) {
        return Promise.resolve(vibeApiFailure(0, "Vibe session transport is unavailable.", { network_error: true }));
    }
    return call(path, options).then(function (response) {
        var status = response.status;
        return response.json().then(function (data) {
            if (!response.ok) {
                var message = data && (data.error || data.message);
                return vibeApiFailure(status, message, data && data.code ? { code: data.code } : null);
            }
            if (data && typeof data === "object" && data.success === false) {
                data.http_status = status;
                data.auth_required = status === 401 || data.auth_required === true;
                return data;
            }
            return data;
        }, function () {
            if (!response.ok) return vibeApiFailure(status);
            return vibeApiFailure(status, "invalid JSON response", { malformed: true });
        });
    }, function (error) {
        return vibeApiFailure(0, (error && error.message) || "network error", { network_error: true });
    });
}

/*
 * Normalizes a /api/vibe/projects payload for the project pickers:
 *   ok    -> at least one project
 *   empty -> HTTP 200 with an empty array (the only "create your first" case)
 *   auth  -> 401 (offer sign-in)
 *   error -> 403/503/malformed/network (offer retry, keep the known project)
 */
function vibeProjectsResult(data) {
    if (!data || typeof data !== "object") {
        return { state: "error", projects: null, error: "invalid response", status: 0 };
    }
    var status = Number(data.http_status) || 0;
    var failed = data.success === false || status >= 400 || !!data.network_error || data.malformed === true;
    if (failed) {
        return {
            state: status === 401 || data.auth_required === true ? "auth" : "error",
            projects: null,
            error: data.error || ("HTTP " + status),
            status: status,
        };
    }
    if (!Array.isArray(data.projects)) {
        return { state: "error", projects: null, error: "malformed project list", status: status };
    }
    var malformedProject = data.projects.some(function (project) {
        if (!project || typeof project !== "object" || Array.isArray(project)) return true;
        var id = project.project_id != null ? project.project_id : project.id;
        return id == null || String(id).trim() === "";
    });
    if (malformedProject) {
        return { state: "error", projects: null, error: "", status: status };
    }
    return {
        state: data.projects.length ? "ok" : "empty",
        projects: data.projects,
        error: "",
        status: status,
    };
}

function esc(s) {
    var d = document.createElement("div");
    d.textContent = s == null ? "" : String(s);
    return d.innerHTML;
}
