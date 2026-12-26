"use strict";
// #3385 — Monitoring live view driven by /api/monitoring/live/snapshot.
// One timer per attached live view; missing samples stay "—"; source/time under
// every tile; stopped feeds mark stale/offline keeping the last value visible;
// `prefers-reduced-motion` always wins.
(function () {
    var POLL_MS = 5000;
    var REQUEST_TIMEOUT_MS = 5000;
    var CORE = ["sessions", "cpu", "memory", "disk"];
    var SERVICE_MAP = { postgresql: "postgresql", valkey: "cache", otterio: "drive", llm: "botmodels" };
    var registry = window.__gbLiveTelemetryRegistry;
    if (!registry) { registry = { owners: [], nextId: 0 }; window.__gbLiveTelemetryRegistry = registry; }
    function ownerForRoot(root) {
        for (var i = 0; i < registry.owners.length; i += 1) {
            if (registry.owners[i].state.root === root) return registry.owners[i];
        }
        return null;
    }
    function lastOwner() { return registry.owners.length ? registry.owners[registry.owners.length - 1] : null; }
    function dropOwner(owner) {
        var index = registry.owners.indexOf(owner);
        if (index !== -1) registry.owners.splice(index, 1);
    }

    function ensureShared() {
        var shared = window.__gbLiveTelemetry;
        if (!shared || typeof shared.poll !== "function") {
            shared = window.__gbLiveTelemetry = { root: null, timer: null, controller: null, lastOk: null, attached: false, poll: null };
        }
        function active() { return shared.__root ? ownerForRoot(shared.__root) : lastOwner(); }
        shared.poll = function () {
            var owner = active();
            if (owner && typeof owner.poll === "function") owner.poll();
        };
        ["root", "timer", "controller", "lastOk", "attached"].forEach(function (name) {
            if (typeof Object.defineProperty !== "function") return;
            try {
                Object.defineProperty(shared, name, {
                    configurable: true, enumerable: true,
                    get: function () { var owner = active(); return owner ? owner.state[name] : null; },
                    set: function (value) { var owner = active(); if (owner) owner.state[name] = value; }
                });
            } catch (error) { /* older host */ }
        });
        return shared;
    }
    function t(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }
    function formatTime(value) {
        if (!value) return "";
        var parsed = new Date(value);
        return isNaN(parsed.getTime()) ? String(value) : parsed.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    }
    function formatSample(sample) {
        if (!sample || sample.value === null || sample.value === undefined) return "—";
        var unit = sample.unit || "";
        if (unit === "%") return sample.value.toFixed(1) + "%";
        if (unit === "ms") return Math.round(sample.value) + " ms";
        return unit === "count" ? String(Math.round(sample.value)) : String(sample.value);
    }
    function scopeOf(root) {
        var host = root && typeof root.closest === "function" ? root.closest(".window-element, .window-element-glass, .window, .monitoring-container") : null;
        return host || document;
    }
    function scopedById(root, id) {
        var scope = root ? scopeOf(root) : document;
        var local = scope && scope !== document && typeof scope.querySelector === "function" ? scope.querySelector("#" + id) : null;
        if (local) return local;
        var found = document && typeof document.getElementById === "function" ? document.getElementById(id) : null;
        if (found) return found;
        var queried = document && typeof document.querySelector === "function" ? document.querySelector("#" + id) : null;
        if (queried) return queried;
        return root && typeof root.querySelector === "function" ? root.querySelector("#" + id) : null;
    }
    function scopedSelector(root, selector) {
        var scope = root ? scopeOf(root) : document;
        var local = scope && scope !== document && typeof scope.querySelector === "function" ? scope.querySelector(selector) : null;
        if (local) return local;
        var found = document && typeof document.querySelector === "function" ? document.querySelector(selector) : null;
        if (found) return found;
        return root && typeof root.querySelector === "function" ? root.querySelector(selector) : null;
    }
    function setText(state, selector, value) {
        var node = state.root ? state.root.querySelector(selector) : null;
        if (node) node.textContent = value;
    }
    function setRootState(state, next) {
        if (!state.root) return;
        state.root.setAttribute("data-telemetry-state", next);
        var svg = state.root.querySelector("svg");
        if (!svg) return;
        var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
        if (next === "live" && !reduce) {
            if (svg.unpauseAnimations) svg.unpauseAnimations();
        } else if (svg.pauseAnimations) {
            svg.pauseAnimations();
        }
    }
    function setStatus(state, stateName, text, stamp) {
        var strip = scopedSelector(state.root, "#telemetry-status");
        if (!strip) return;
        var changed = strip.getAttribute("data-telemetry-state") !== stateName;
        strip.setAttribute("data-telemetry-state", stateName);
        var dot = strip.querySelector(".telemetry-dot");
        if (dot) dot.setAttribute("data-telemetry-state", stateName);
        var label = strip.querySelector("[data-telemetry-status-text]");
        if (label) label.textContent = text;
        var stampNode = strip.querySelector("[data-telemetry-stamp]");
        if (stampNode) stampNode.textContent = stamp ? t("monitoring-telemetry-updated", "Updated") + " " + stamp : "";
        var windowNode = strip.querySelector("[data-telemetry-window]");
        if (windowNode && state.threshold) windowNode.textContent = t("monitoring-telemetry-window", "Freshness window") + " " + state.threshold + "s";
        var headerStamp = scopedSelector(state.root, ".monitoring-header [data-telemetry-header-stamp]");
        if (headerStamp) headerStamp.textContent = stamp ? t("monitoring-telemetry-updated", "Updated") + " " + stamp : t("monitoring-telemetry-unknown", "No samples yet");
        var retry = strip.querySelector("[data-telemetry-retry]");
        if (retry) retry.hidden = stateName === "live";
        // Only a state transition is a meaningful announcement; stale/offline
        // are service warnings and keep their assertive severity and time.
        if (changed && window.GBLiveUpdates) {
            var urgent = stateName === "stale" || stateName === "offline";
            window.GBLiveUpdates.announce(
                text + (stamp ? " — " + t("monitoring-telemetry-updated", "Updated") + " " + stamp : ""),
                urgent ? "critical" : "normal"
            );
        }
    }
    function renderMetric(state, sample) {
        if (!sample) return;
        setText(state, '[data-telemetry-value="' + sample.id + '"]', formatSample(sample));
        var freshness = sample.status === "live" ? "" : " · " + t("monitoring-telemetry-" + sample.status, sample.status);
        var observed = sample.observed_at ? formatTime(sample.observed_at) : t("monitoring-telemetry-never", "never");
        setText(state, '[data-telemetry-meta="' + sample.id + '"]',
            (sample.source || "") + (sample.scope ? " (" + sample.scope + ")" : "") + " · " + observed + freshness);
        var tile = state.root ? state.root.querySelector('[data-telemetry-tile="' + sample.id + '"]') : null;
        if (tile) tile.setAttribute("data-sample-status", sample.status || "unknown");
        if (sample.id === "cpu" || sample.id === "memory" || sample.id === "disk") renderBar(state, sample);
    }
    function renderBar(state, sample) {
        var fill = state.root ? state.root.querySelector('[data-telemetry-fill="' + sample.id + '"]') : null;
        var label = state.root ? state.root.querySelector('[data-telemetry-bar-value="' + sample.id + '"]') : null;
        var known = sample.value !== null && sample.value !== undefined;
        if (fill) fill.setAttribute("width", String((known ? Math.max(0, Math.min(100, sample.value)) : 0) * 0.9));
        if (label) label.textContent = known ? sample.value.toFixed(0) + "%" : "—";
        var bar = state.root ? state.root.querySelector('[data-telemetry-bar="' + sample.id + '"]') : null;
        if (bar) bar.setAttribute("data-sample-status", sample.status || "unknown");
    }
    function renderServices(state, services, feedOffline) {
        var byId = Object.create(null);
        (services || []).forEach(function (sample) { if (sample) byId[sample.id] = sample; });
        Object.keys(SERVICE_MAP).forEach(function (id) {
            var target = SERVICE_MAP[id];
            var sample = byId[id];
            var known = sample && sample.observed_at &&
                ((sample.text === "running" && (sample.status === "live" || sample.status === "stale")) ||
                 (sample.text === "stopped" && (sample.status === "offline" || sample.status === "stale")));
            var stale = known && (feedOffline || sample.status === "stale");
            var indicator = !known ? "unknown" : (stale ? "warning" : sample.text);
            var dot = state.root ? state.root.querySelector('[data-status="' + target + '"]') : null;
            if (dot) {
                dot.classList.remove("running", "warning", "stopped", "unknown");
                dot.classList.add(indicator);
            }
            var meta = known ? t("monitoring-telemetry-probe", "probe") + " " + formatTime(sample.observed_at)
                : t("monitoring-telemetry-unknown", "No samples yet");
            if (stale) {
                var lastStatus = sample.text === "running" ? t("monitoring-telemetry-running", "Running")
                    : t("monitoring-telemetry-stopped", "Stopped");
                meta += " · " + t("monitoring-telemetry-stale-label", "Stale") + " (" + lastStatus + ")";
            }
            setText(state, '[data-telemetry-service-meta="' + target + '"]', meta);
        });
        ["qdrant", "vault"].forEach(function (id) {
            setText(state, '[data-telemetry-service-meta="' + id + '"]', t("monitoring-telemetry-not-probed", "not probed"));
        });
    }
    function renderActivity(state, snapshot) {
        var activity = snapshot.activity;
        var node = state.root ? state.root.querySelector("[data-telemetry-activity]") : null;
        if (node) {
            node.removeAttribute("data-i18n");
            node.textContent = activity || t("monitoring-telemetry-no-traffic", "No live traffic recorded");
        }
        var dot = state.root ? state.root.querySelector("[data-telemetry-activity-dot]") : null;
        if (dot) dot.setAttribute("fill", activity ? "var(--id-success)" : "#64748b");
    }
    function evaluate(state, snapshot) {
        state.displayedSnapshot = snapshot;
        var metrics = snapshot.metrics || [];
        state.threshold = snapshot.freshness_threshold_seconds || state.threshold;
        var byId = {};
        metrics.forEach(function (sample) { byId[sample.id] = sample; });
        metrics.forEach(function (sample) { renderMetric(state, sample); });
        renderServices(state, snapshot.services);
        renderActivity(state, snapshot);
        var liveCore = CORE.filter(function (id) { return byId[id] && byId[id].status === "live"; }).length;
        var anyKnown = metrics.some(function (sample) { return sample.status !== "unknown"; });
        var next = liveCore === CORE.length ? "live" : (anyKnown ? "stale" : "unknown");
        setRootState(state, next);
        var stamp = formatTime(snapshot.generated_at) || state.lastOk;
        if (next === "live") setStatus(state, "live", t("monitoring-telemetry-live", "Live telemetry"), stamp);
        else if (next === "stale") setStatus(state, "stale", t("monitoring-telemetry-stale", "Stale — showing the last sample"), stamp);
        else setStatus(state, "unknown", t("monitoring-telemetry-unknown", "No samples yet"), stamp);
        if (window.__gbLiveDrilldown && typeof window.__gbLiveDrilldown.refresh === "function") {
            window.__gbLiveDrilldown.__root = state.root;
            window.__gbLiveDrilldown.refresh();
            window.__gbLiveDrilldown.__root = null;
        }
    }
    // A failed poll is a state change like any other. While paused it is folded
    // into the same coalesced queue, applied only when the view resumes.
    function offlinePayload() { return { __telemetryOffline: true }; }
    function markOfflineState(state) {
        setRootState(state, "offline");
        var stamp = state.lastOk ? formatTime(state.lastOk) : "";
        setStatus(state, "offline", t("monitoring-telemetry-offline", "Telemetry unavailable") +
            (stamp ? " — " + t("monitoring-telemetry-updated", "Updated") + " " + stamp : ""), stamp);
        var msg = state.root ? state.root.querySelector("[data-telemetry-activity]") : null;
        if (msg) { msg.removeAttribute("data-i18n"); msg.textContent = t("monitoring-telemetry-offline", "Telemetry unavailable"); }
        var activityDot = state.root ? state.root.querySelector("[data-telemetry-activity-dot]") : null;
        if (activityDot) activityDot.setAttribute("fill", "#64748b");
        // A failed feed does not prove a service stopped. Preserve the last probe as stale.
        renderServices(state, state.displayedSnapshot && state.displayedSnapshot.services, true);
        var core = state.root ? state.root.querySelector("[data-telemetry-core-status]") : null;
        if (core) core.textContent = t("monitoring-telemetry-unknown", "Unknown");
    }
    function windowIdOf(root) {
        var host = root && typeof root.closest === "function"
            ? root.closest(".window-element, .window-element-glass, .window") : null;
        return host && host.id ? String(host.id).replace(/^window-/, "") : "";
    }
    function instanceKeyFor(root) {
        if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
            var key = window.GBAppLifecycle.instanceId(root);
            if (key) return key;
        }
        return windowIdOf(root) || "monitoring";
    }
    function createOwner(root) {
        var owner = { state: null, poll: null, attach: null, dispose: null };
        var live = null;
        var state = {
            ownerId: ++registry.nextId, root: root, scope: null, windowId: "", instanceKey: "", offDispose: null,
            timer: null, pollTimeout: null, controller: null, requestId: 0, lastOk: null, attached: false,
            disposed: false, poll: null, compare: null, live: null, retry: null, retryClick: null,
            displayedSnapshot: null, threshold: 0, listeners: null
        };
        function markOffline() { markOfflineState(state); }
        function applyPayload(payload) {
            if (state.disposed || !state.attached) return;
            if (payload && payload.__telemetryOffline) { markOffline(); return; }
            evaluate(state, payload);
        }
        function stop() {
            if (state.timer) { clearInterval(state.timer); state.timer = null; }
            if (state.pollTimeout) { clearTimeout(state.pollTimeout); state.pollTimeout = null; }
            if (state.controller) { state.controller.abort(); state.controller = null; }
            state.requestId += 1;
            state.attached = false;
        }
        function bindRetry() {
            var retry = scopedSelector(state.root, "#telemetry-status [data-telemetry-retry]");
            if (!retry) return;
            if (state.retry === retry && state.retryClick) return;
            if (state.retry && state.retryClick && typeof state.retry.removeEventListener === "function") {
                state.retry.removeEventListener("click", state.retryClick);
            }
            retry.dataset.bound = "1";
            state.retry = retry;
            state.retryClick = poll;
            retry.addEventListener("click", poll);
        }
        function bindListeners() {
            var listeners = {
                visibility: function () {
                    if (state.disposed || !state.attached) return;
                    if (!state.root || !state.root.isConnected) { dispose(); return; }
                    if (!document.hidden) poll();
                },
                close: function (event) {
                    if (state.disposed || !state.attached) return;
                    var id = event && event.detail && event.detail.id;
                    if (!id) return;
                    if (state.windowId && id === state.windowId) { dispose(); return; }
                    var body = document.getElementById ? document.getElementById("window-body-" + id) : null;
                    if (body && state.root && typeof body.contains === "function" && body.contains(state.root)) dispose();
                },
                pagehide: function () { dispose(); },
                beforeunload: function () { dispose(); }
            };
            state.listeners = listeners;
            if (document && typeof document.addEventListener === "function") {
                document.addEventListener("visibilitychange", listeners.visibility);
                document.addEventListener("gb-window-close", listeners.close);
            }
            if (window && typeof window.addEventListener === "function") {
                window.addEventListener("pagehide", listeners.pagehide);
                window.addEventListener("beforeunload", listeners.beforeunload);
            }
        }
        function unbindListeners() {
            var listeners = state.listeners;
            state.listeners = null;
            if (!listeners) return;
            if (document && typeof document.removeEventListener === "function") {
                document.removeEventListener("visibilitychange", listeners.visibility);
                document.removeEventListener("gb-window-close", listeners.close);
            }
            if (window && typeof window.removeEventListener === "function") {
                window.removeEventListener("pagehide", listeners.pagehide);
                window.removeEventListener("beforeunload", listeners.beforeunload);
            }
        }
        function dispose() {
            if (state.disposed) return;
            state.disposed = true;
            stop();
            unbindListeners();
            if (state.retry && state.retryClick) {
                if (typeof state.retry.removeEventListener === "function") state.retry.removeEventListener("click", state.retryClick);
                if (state.retry.dataset) delete state.retry.dataset.bound;
            }
            state.retry = null;
            state.retryClick = null;
            if (live && typeof live.destroy === "function") live.destroy();
            live = null;
            state.live = null;
            if (state.compare && typeof state.compare.destroy === "function") state.compare.destroy();
            state.compare = null;
            if (typeof state.offDispose === "function") { state.offDispose(); state.offDispose = null; }
            var shared = window.__gbLiveTelemetry;
            if (shared && shared.__root === root) shared.__root = null;
            state.displayedSnapshot = null;
            state.lastOk = null;
            state.threshold = 0;
            state.scope = null;
            state.poll = null;
            var previousRoot = state.root;
            state.root = null;
            state.attached = false;
            dropOwner(owner);
            if (previousRoot) root = null;
        }
        function poll() {
            if (state.disposed || !state.attached) return;
            if (!state.root || !state.root.isConnected) { dispose(); return; }
            if (document.hidden) return;
            if (state.controller) state.controller.abort();
            if (state.pollTimeout) { clearTimeout(state.pollTimeout); state.pollTimeout = null; }
            var controller = new AbortController();
            var requestId = ++state.requestId;
            var ownerId = state.ownerId;
            state.controller = controller;
            var timeout = setTimeout(function () {
                if (state.ownerId === ownerId && state.controller === controller && state.requestId === requestId) controller.abort();
            }, REQUEST_TIMEOUT_MS);
            state.pollTimeout = timeout;
            fetch("/api/monitoring/live/snapshot", {
                credentials: "same-origin",
                headers: { Accept: "application/json" },
                signal: controller.signal
            })
                .then(function (response) {
                    if (!response.ok) throw new Error("HTTP " + response.status);
                    return response.json();
                })
                .then(function (snapshot) {
                    if (state.disposed || !state.attached) return;
                    if (state.ownerId !== ownerId || state.requestId !== requestId || state.controller !== controller) return;
                    if (!state.root || !state.root.isConnected) { dispose(); return; }
                    if (!snapshot || snapshot.connection !== "connected") throw new Error("telemetry disconnected");
                    state.lastOk = snapshot.generated_at;
                    if (live && live.isPaused()) state.compare && state.compare.offer(snapshot);
                    if (live) live.offer(snapshot);
                    else evaluate(state, snapshot);
                    var core = state.root ? state.root.querySelector("[data-telemetry-core-status]") : null;
                    if (core) core.textContent = t("monitoring-telemetry-live", "Live telemetry");
                })
                .catch(function (error) {
                    if (state.disposed || !state.attached) return;
                    if (state.ownerId !== ownerId || state.requestId !== requestId || state.controller !== controller) return;
                    if (!state.root || !state.root.isConnected) return;
                    // Paused views stay frozen: hold the offline transition in the coalesced queue.
                    if (live && live.isPaused()) {
                        if (state.compare) state.compare.markUnavailable();
                        live.offer(offlinePayload());
                        return;
                    }
                    markOffline();
                })
                .finally(function () {
                    if (state.pollTimeout === timeout) { clearTimeout(timeout); state.pollTimeout = null; }
                    if (state.controller === controller && state.requestId === requestId) state.controller = null;
                });
        }
        state.poll = poll;
        function attach() {
            if (state.root === root && state.attached) return;
            state.disposed = false;
            state.attached = true;
            state.displayedSnapshot = null;
            state.lastOk = null;
            state.threshold = 0;
            state.requestId += 1;
            state.scope = scopeOf(root);
            state.windowId = windowIdOf(root);
            state.instanceKey = instanceKeyFor(root);
            if (live && typeof live.destroy === "function") live.destroy();
            live = null;
            state.live = null;
            if (state.compare && typeof state.compare.destroy === "function") state.compare.destroy();
            state.compare = window.GBTelemetryCompare ? window.GBTelemetryCompare.create({
                root: root, t: t, formatSample: formatSample, formatTime: formatTime
            }) : null;
            if (window.GBLiveUpdates) {
                live = window.GBLiveUpdates.create({
                    root: root,
                    pause: scopedById(root, "monitoring-pause-updates"),
                    pending: scopedById(root, "monitoring-pending"),
                    onApply: function (payload) { applyPayload(payload); },
                    onPause: function () {
                        if (state.compare) state.compare.captureBaseline(state.displayedSnapshot);
                        setRootState(state, "paused");
                    },
                    onResume: function () {
                        if (state.compare) state.compare.clear();
                        if (state.attached && !state.disposed) poll();
                    }
                });
                state.live = live;
            } else if (state.compare) state.compare.clear();
            setRootState(state, "unknown");
            bindRetry();
            state.poll = poll;
            if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function" && state.instanceKey) {
                state.offDispose = window.GBAppLifecycle.onDispose(state.instanceKey, dispose);
            }
            bindListeners();
            poll();
            state.timer = setInterval(poll, POLL_MS);
        }
        owner.state = state; owner.poll = poll; owner.attach = attach; owner.dispose = dispose;
        return owner;
    }
    ensureShared();
    function attachRoot(candidate) {
        if (!candidate) return;
        var existing = ownerForRoot(candidate);
        if (existing && existing.state.root === candidate && existing.state.attached) return;
        if (existing) existing.dispose();
        var owner = createOwner(candidate);
        registry.owners.push(owner);
        owner.attach();
    }
    registry.owners.slice(0).forEach(function (owner) {
        if (!owner.state.root || !owner.state.root.isConnected) owner.dispose();
    });
    var roots = [];
    if (document.querySelectorAll) {
        var found = document.querySelectorAll("#live-view");
        for (var i = 0; i < found.length; i += 1) if (found[i]) roots.push(found[i]);
    }
    if (!roots.length && document.getElementById) { var single = document.getElementById("live-view"); if (single) roots.push(single); }
    for (var j = 0; j < roots.length; j += 1) attachRoot(roots[j]);
})();
