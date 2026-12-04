"use strict";
(function () {
    var A = window.GBAssistant;
    var POLL_TIMEOUT = 8000, POLL_SLOTS = 2, POLL_BACKOFF = 30000;
    var LIST_TIMEOUT = 15000, PAGE = 50, PAGE_CAP = 200;
    var VM_STATES = ["stopped", "starting", "unavailable"];
    var VM_SERVICE = { incus_service_restarting: "service_restarting", incus_service_failed: "service_failed" };

    A.fetchJSON = function (path, init, ms) {
        var ctrl = new AbortController();
        var timer = setTimeout(function () { ctrl.abort(); }, ms || LIST_TIMEOUT);
        return A.apiFetch(path, Object.assign({}, init || {}, { signal: ctrl.signal }))
            .then(function (r) {
                return r.text().then(function (text) {
                    var data = null;
                    try { data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
                    return { ok: r.ok, status: r.status, data: data };
                });
            })
            .catch(function (err) {
                if (!ctrl.signal.aborted) { throw err; }
                var late = new Error("timeout");
                late.timeout = true;
                throw late;
            })
            .finally(function () { clearTimeout(timer); });
    };

    A.vmState = function (res) {
        if (!res || res.skipped) { return null; }
        var service = A.vmServiceState(res.data);
        if (service) { return service; }
        if (res.status === 503) { return "unavailable"; }
        var s = res.data && typeof res.data.status === "string" ? res.data.status.toLowerCase() : "";
        return VM_STATES.indexOf(s) >= 0 ? s : null;
    };

    A.vmServiceState = function (data) {
        var code = data && typeof data.code === "string" ? data.code : "";
        return Object.prototype.hasOwnProperty.call(VM_SERVICE, code) ? VM_SERVICE[code] : null;
    };

    var inflight = {}, busy = 0;
    A.pollJSON = function (url, opts) {
        opts = opts || {};
        var key = opts.inflightKey || url;
        if (inflight[key]) { return inflight[key]; }
        if (busy >= POLL_SLOTS) { return Promise.resolve({ skipped: true }); }
        busy++;
        var p = A.fetchJSON(url, opts.init, opts.timeout || POLL_TIMEOUT)
            .then(function (res) { res.failed = !res.ok; return res; },
                function (err) { return { ok: false, status: 0, failed: true, timeout: !!err.timeout }; })
            .then(function (res) { busy--; delete inflight[key]; return res; });
        inflight[key] = p;
        return p;
    };

    A.poller = function (run, opts) {
        var every = opts.every, backoff = opts.backoff || POLL_BACKOFF;
        var on = false, going = false, timer = 0, nextAt = 0;
        function due() { return on && !document.hidden && (!opts.when || opts.when()); }
        function plan(ms) {
            clearTimeout(timer);
            timer = 0;
            nextAt = Date.now() + ms;
            if (due()) { timer = setTimeout(tick, ms); }
        }
        function tick() {
            timer = 0;
            if (!due() || going) { return; }
            going = true;
            Promise.resolve().then(run).then(function (ms) {
                return typeof ms === "number" ? ms : every;
            }, function () { return backoff; }).then(function (ms) {
                going = false;
                if (on) { plan(ms); }
            });
        }
        function wake() {
            if (!due()) { clearTimeout(timer); timer = 0; return; }
            if (!timer && !going) { timer = setTimeout(tick, Math.max(0, nextAt - Date.now())); }
        }
        document.addEventListener("visibilitychange", wake);
        return {
            start: function (delay) { if (on) { wake(); return; } on = true; plan(delay || 0); },
            stop: function () { on = false; clearTimeout(timer); timer = 0; },
            now: function () { if (on && !going) { plan(0); } },
            wake: wake,
            running: function () { return on; }
        };
    };


    var listSeq = 0, offsetPaging = false, moreBusy = false;
    A.sessionsMore = false;
    A.sessionsTotal = null;

    function listUrl(offset, limit) {
        return "/api/chat/history/sessions?limit=" + limit + (offset ? "&offset=" + offset : "") +
            "&bot_name=" + encodeURIComponent(A.botName);
    }
    function mapSession(s) {
        return { id: s.session_id || s.id, title: s.title, updated_at: s.updated_at || s.created_at };
    }
    function noteMore(data, got, asked) {
        offsetPaging = typeof data.has_more === "boolean" || typeof data.total === "number";
        A.sessionsTotal = typeof data.total === "number" ? data.total : null;
        if (typeof data.has_more === "boolean") { A.sessionsMore = data.has_more; }
        else if (A.sessionsTotal !== null) { A.sessionsMore = A.sessions.length < A.sessionsTotal; }
        else { A.sessionsMore = got >= asked && asked < PAGE_CAP; }
    }

    A.loadSessions = async function () {
        var seq = ++listSeq, old = A.sessions || [];
        var limit = Math.min(PAGE_CAP, Math.max(PAGE, old.length));
        try {
            var res = await A.fetchJSON(listUrl(0, limit), null, LIST_TIMEOUT);
            if (seq !== listSeq || !res.ok || !res.data) { return; }
            var fresh = (res.data.sessions || []).map(mapSession), seen = {};
            fresh.forEach(function (s) { seen[s.id] = true; });
            var got = fresh.length;
            if (old.length > limit) {
                fresh = fresh.concat(old.slice(limit).filter(function (s) { return !seen[s.id]; }));
            }
            A.sessions = fresh;
            noteMore(res.data, got, limit);
        } catch (e) {
            console.warn("[assistant] sessions fetch failed:", e);
        }
    };

    A.loadMoreSessions = async function () {
        if (moreBusy || !A.sessionsMore) { return false; }
        moreBusy = true;
        var seq = ++listSeq, have = (A.sessions || []).length;
        var limit = offsetPaging ? PAGE : Math.min(PAGE_CAP, have + PAGE);
        try {
            var res = await A.fetchJSON(listUrl(offsetPaging ? have : 0, limit), null, LIST_TIMEOUT);
            if (seq !== listSeq || !res.ok || !res.data) { return false; }
            var page = (res.data.sessions || []).map(mapSession);
            if (offsetPaging) {
                var seen = {};
                A.sessions.forEach(function (s) { seen[s.id] = true; });
                A.sessions = A.sessions.concat(page.filter(function (s) { return !seen[s.id]; }));
            } else {
                A.sessions = page;
            }
            noteMore(res.data, page.length, limit);
            return A.sessions.length > have;
        } catch (e) {
            console.warn("[assistant] more sessions failed:", e);
            return false;
        } finally {
            moreBusy = false;
        }
    };

    A.loadSessionMessages = async function (sessId) {
        var res = await A.fetchJSON("/api/chat/history/sessions/" + encodeURIComponent(sessId) +
            "/messages?limit=500&offset=0&include_activities=1", null, LIST_TIMEOUT);
        if (!res.ok) { throw new Error("HTTP " + res.status); }
        var data = res.data || {};
        if (sessId === A.currentSessionId) { A._lastHistoryActivities = data.activities || []; }
        return data.messages || [];
    };
})();
