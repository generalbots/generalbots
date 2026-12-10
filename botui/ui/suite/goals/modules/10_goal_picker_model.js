"use strict";

/*
 * #3218 — goal picker, part 1 of 3: the model.
 *
 * Pure functions shared by the picker DOM and its tests: the activity subject
 * grammar, the objective search, the chip projection and the two request
 * shapes. The picker attaches an activity to an objective through the
 * `entity_links` store (#3219) — source = activity, target = `gb://goal/<id>`
 * — so the Related panel and this picker render the same record.
 */
(function () {
    var api = window.GBGoalPicker = window.GBGoalPicker || {};

    var KINDS = {
        contact: "crm",
        person: "people",
        deal: "crm",
        lead: "crm",
        account: "crm",
        task: "tasks",
        ticket: "tickets",
        message: "mail",
        event: "calendar",
        document: "docs",
        sheet: "sheet",
        project: "project",
        product: "retail",
        branch: "retail",
        supplier: "retail"
    };
    var ALIASES = { mail: "message", doc: "document", docs: "document", calendar: "event", objective: "goal" };
    var ID_RE = /^[A-Za-z0-9._@-]{1,128}$/;
    var UUID_RE = /^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/;
    var MAX_TITLE = 500;

    api.TTL = 60000;
    api.cache = { at: 0, pending: null };

    function t(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function token() {
        try {
            var direct = (window.localStorage && localStorage.getItem("gb-access-token")) ||
                (window.sessionStorage && sessionStorage.getItem("gb-access-token"));
            if (direct) return direct;
        } catch (_) {   }
        try {
            var match = String(document.cookie || "").match(/(?:^|;\s*)management_token=([^;]+)/);
            if (match && match[1]) return decodeURIComponent(match[1]);
        } catch (_) {   }
        return "";
    }

    function headers(json) {
        var value = {};
        var access = token();
        if (access) value.Authorization = "Bearer " + access;
        if (json) value["Content-Type"] = "application/json";
        return value;
    }

    /* `<kind>:<id>` and `gb://<kind>/<id>` name the same activity. */
    function parseSubject(raw) {
        if (typeof raw !== "string") return null;
        var value = raw.trim();
        if (!value) return null;
        var kind;
        var id;
        if (value.indexOf("gb://") === 0) {
            var rest = value.slice(5);
            var slash = rest.indexOf("/");
            if (slash <= 0) return null;
            kind = rest.slice(0, slash).toLowerCase();
            id = rest.slice(slash + 1);
        } else {
            var colon = value.indexOf(":");
            if (colon <= 0) return null;
            kind = value.slice(0, colon).toLowerCase();
            id = value.slice(colon + 1);
        }
        kind = ALIASES[kind] || kind;
        if (!KINDS[kind] || !ID_RE.test(id) || id.indexOf("..") !== -1) return null;
        return { kind: kind, id: id, app: KINDS[kind], value: kind + ":" + id };
    }

    /* Exactly what the server returned, then filtered locally: a private goal
       the server omitted can never be offered by the picker. */
    function filterObjectives(list, query) {
        var items = (Array.isArray(list) ? list : []).filter(function (goal) {
            return goal && goal.id && goal.title;
        });
        var term = String(query || "").trim().toLowerCase();
        if (!term) return items.slice();
        return items.filter(function (goal) {
            return String(goal.title).toLowerCase().indexOf(term) !== -1;
        });
    }

    function chipModel(goal) {
        var id = String((goal && goal.id) || "");
        return {
            id: id,
            title: String((goal && goal.title) || "").slice(0, MAX_TITLE),
            link: "gb://goal/" + id
        };
    }

    /* The single model the DOM renders. `empty` is "" while loading,
       "no-goals" when the caller has none, "no-match" when the search misses. */
    function pickerModel(state) {
        var goals = (state.goals || []).map(chipModel).filter(function (chip, index, all) {
            if (!chip.id) return false;
            return all.map(function (other) { return other.id; }).indexOf(chip.id) === index;
        });
        var options = filterObjectives(state.objectives, state.query).map(chipModel);
        var empty = "";
        if (state.objectivesLoaded) {
            empty = (state.objectives || []).length ? (options.length ? "" : "no-match") : "no-goals";
        }
        return { chips: goals, options: options, empty: empty, query: state.query || "" };
    }

    function attachRequest(subject, objectiveId) {
        return {
            url: "/api/goals/links",
            method: "POST",
            body: { subject: subject, objective_id: String(objectiveId || "") }
        };
    }

    function detachRequest(subject, objectiveId) {
        return {
            url: "/api/goals/links?subject=" + encodeURIComponent(subject) +
                "&objective_id=" + encodeURIComponent(String(objectiveId || "")),
            method: "DELETE"
        };
    }

    api.t = t;
    api.token = token;
    api.headers = headers;
    api.parseSubject = parseSubject;
    api.filterObjectives = filterObjectives;
    api.chipModel = chipModel;
    api.pickerModel = pickerModel;
    api.attachRequest = attachRequest;
    api.detachRequest = detachRequest;
    api.KINDS = KINDS;
    api.isUUID = function (value) { return UUID_RE.test(String(value || "")); };
})();
