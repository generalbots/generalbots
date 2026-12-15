(function (D) {
    "use strict";
    var M = D.__db = D.__db || {};
    var D = window.VibeDialogs;

    function defaultState() {
        return {
            tables: [],
            table: null,
            page: 1,
            pageSize: 100,
            cols: [],
            rows: [],
            pk: null,
            env: "production",
            mode: "table",
            ready: false,
            loadSeq: 0,
            schemaSeq: 0,
            querySeq: 0,
            queryDurationMs: 0,
            queryAffected: null,
            queryError: null,
            activeLoad: null,
            activeQuery: null,
            drafts: {},
        };
    }

    M.defaultState = defaultState;
    M.state = defaultState();

    function envText(key, fallback, params) {
        if (typeof window.gbT !== "function") return fallback;
        var value = window.gbT(key, fallback, params || {});
        return value == null ? fallback : String(value);
    }

    function projectId() {
        return (typeof window.currentProjectId !== "undefined" && window.currentProjectId) ||
            (function () {
                try { return sessionStorage.getItem("gb-vibe-project-id") || ""; } catch (e) { return ""; }
            })() || "";
    }

    function apiEnv(path, options, ctx) {
        options = options || {};
        options.headers = options.headers || {};
        var env = ctx && ctx.env ? ctx.env : M.state.env;
        var pid = ctx && Object.prototype.hasOwnProperty.call(ctx, "projectId") ? ctx.projectId : projectId();
        options.headers["X-Db-Env"] = env;
        if (pid) options.headers["X-Vibe-Project"] = pid;
        return D.api(path, options);
    }

    function dbName() {
        var pid = M.projectId();
        if (!pid) return "no project selected";
        var name = "";
        try { name = sessionStorage.getItem("gb-vibe-project-name") || ""; } catch (e) { window.gbLogError ? gbLogError(e, "dbName") : console.error("dbName", e); }
        var slug = String(name).toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 32) || "app";
        return "app_…_" + slug + (M.state.env === "dev" ? "_dev" : "");
    }

    function cellValue(row, col, index) {
        if (!row || typeof row !== "object") return undefined;
        if (Object.prototype.hasOwnProperty.call(row, col)) return row[col];
        var key = "c" + (index + 1);
        if (Object.prototype.hasOwnProperty.call(row, key)) return row[key];
        return undefined;
    }

    function csvText(value) {
        if (value == null) return "";
        if (typeof value === "boolean") return value ? "true" : "false";
        if (typeof value === "object") {
            try { return JSON.stringify(value); } catch (e) { return String(value); }
        }
        return String(value);
    }

    function csvQuote(value) {
        return '"' + csvText(value).replace(/"/g, '""') + '"';
    }

    function buildCsv(cols, rows) {
        var lines = [cols.map(function (col) { return csvQuote(col); }).join(",")];
        (rows || []).forEach(function (row) {
            lines.push(cols.map(function (col, index) {
                return csvQuote(M.cellValue(row, col, index));
            }).join(","));
        });
        return lines.join("\n");
    }

    function draftKey(table, env, project, pk, col) {
        return [table || "", env || "", project || "", pk == null ? "" : String(pk), col || ""].join("\u0001");
    }

    M.projectId = projectId;
    M.apiEnv = apiEnv;
    M.dbName = dbName;
    M.envText = envText;
    M.cellValue = cellValue;
    M.csvText = csvText;
    M.csvQuote = csvQuote;
    M.buildCsv = buildCsv;
    M.draftKey = draftKey;
})(window.VibeDialogs);
