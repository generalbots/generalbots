"use strict";
// #3385 — Monitoring live view driven by /api/monitoring/live/snapshot.
//
// Rules enforced here:
// * one timer per attached live view (re-attaching replaces it, never stacks);
// * a value is shown only when a sample exists — missing samples stay "—";
// * source and last-sample time sit under every tile;
// * when the feed stops, the view is marked stale/offline, the last value stays
//   visible, and any animation is paused instead of implying activity;
// * `prefers-reduced-motion` always wins.
(function () {
    var POLL_MS = 5000;
    var REQUEST_TIMEOUT_MS = 5000;
    var CORE = ["sessions", "cpu", "memory", "disk"];
    var SERVICE_MAP = {
        postgresql: "postgresql",
        valkey: "cache",
        otterio: "drive",
        llm: "botmodels"
    };

    if (!window.__gbLiveTelemetry) {
        window.__gbLiveTelemetry = { root: null, timer: null, controller: null, lastOk: null, attached: false, poll: null };
    }
    var state = window.__gbLiveTelemetry;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    var live = null;

    function formatTime(value) {
        if (!value) return "";
        var parsed = new Date(value);
        if (isNaN(parsed.getTime())) return String(value);
        return parsed.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    }

    function formatSample(sample) {
        if (!sample || sample.value === null || sample.value === undefined) return "—";
        var unit = sample.unit || "";
        if (unit === "%") return sample.value.toFixed(1) + "%";
        if (unit === "ms") return Math.round(sample.value) + " ms";
        if (unit === "count") return String(Math.round(sample.value));
        return String(sample.value);
    }

    function setText(selector, value) {
        var node = state.root ? state.root.querySelector(selector) : null;
        if (node) node.textContent = value;
    }

    function setRootState(next) {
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

    function setStatus(stateName, text, stamp) {
        var strip = document.querySelector("#telemetry-status");
        if (!strip) return;
        var previous = strip.getAttribute("data-telemetry-state");
        var changed = previous !== stateName;
        strip.setAttribute("data-telemetry-state", stateName);
        var dot = strip.querySelector(".telemetry-dot");
        if (dot) dot.setAttribute("data-telemetry-state", stateName);
        var label = strip.querySelector("[data-telemetry-status-text]");
        if (label) label.textContent = text;
        var stampNode = strip.querySelector("[data-telemetry-stamp]");
        if (stampNode) stampNode.textContent = stamp ? t("monitoring-telemetry-updated", "Updated") + " " + stamp : "";
        var windowNode = strip.querySelector("[data-telemetry-window]");
        if (windowNode && state.threshold) {
            windowNode.textContent = t("monitoring-telemetry-window", "Freshness window") + " " + state.threshold + "s";
        }
        var headerStamp = document.querySelector(".monitoring-header [data-telemetry-header-stamp]");
        if (headerStamp) {
            headerStamp.textContent = stamp
                ? t("monitoring-telemetry-updated", "Updated") + " " + stamp
                : t("monitoring-telemetry-unknown", "No samples yet");
        }
        var retry = strip.querySelector("[data-telemetry-retry]");
        if (retry) retry.hidden = stateName === "live";
        // The visible stamp changes every poll; only a state transition is a
        // meaningful announcement. Stale/offline are service warnings and keep
        // their severity and time in the assertive announcement.
        if (changed && window.GBLiveUpdates) {
            var urgent = stateName === "stale" || stateName === "offline";
            window.GBLiveUpdates.announce(
                text + (stamp ? " — " + t("monitoring-telemetry-updated", "Updated") + " " + stamp : ""),
                urgent ? "critical" : "normal"
            );
        }
    }

    function renderMetric(sample) {
        if (!sample) return;
        setText('[data-telemetry-value="' + sample.id + '"]', formatSample(sample));
        var freshness = sample.status === "live"
            ? ""
            : " · " + t("monitoring-telemetry-" + sample.status, sample.status);
        var observed = sample.observed_at ? formatTime(sample.observed_at) : t("monitoring-telemetry-never", "never");
        setText(
            '[data-telemetry-meta="' + sample.id + '"]',
            (sample.source || "") + (sample.scope ? " (" + sample.scope + ")" : "") + " · " + observed + freshness
        );
        var tile = state.root ? state.root.querySelector('[data-telemetry-tile="' + sample.id + '"]') : null;
        if (tile) tile.setAttribute("data-sample-status", sample.status || "unknown");
        if (sample.id === "cpu" || sample.id === "memory" || sample.id === "disk") {
            renderBar(sample);
        }
    }

    function renderBar(sample) {
        var fill = state.root ? state.root.querySelector('[data-telemetry-fill="' + sample.id + '"]') : null;
        var label = state.root ? state.root.querySelector('[data-telemetry-bar-value="' + sample.id + '"]') : null;
        var known = sample.value !== null && sample.value !== undefined;
        if (fill) {
            var width = known ? Math.max(0, Math.min(100, sample.value)) : 0;
            fill.setAttribute("width", String(width * 0.9));
        }
        if (label) label.textContent = known ? sample.value.toFixed(0) + "%" : "—";
        var bar = state.root ? state.root.querySelector('[data-telemetry-bar="' + sample.id + '"]') : null;
        if (bar) bar.setAttribute("data-sample-status", sample.status || "unknown");
    }

    function renderServices(services) {
        (services || []).forEach(function (sample) {
            var target = SERVICE_MAP[sample.id];
            if (!target) return;
            var dot = state.root ? state.root.querySelector('[data-status="' + target + '"]') : null;
            if (dot) {
                dot.classList.remove("running", "warning", "stopped", "unknown");
                var css = sample.text === "running" ? "running" : "stopped";
                dot.classList.add(css);
            }
            setText(
                '[data-telemetry-service-meta="' + target + '"]',
                t("monitoring-telemetry-probe", "probe") + " " + formatTime(sample.observed_at)
            );
        });
        ["qdrant", "vault"].forEach(function (id) {
            setText(
                '[data-telemetry-service-meta="' + id + '"]',
                t("monitoring-telemetry-not-probed", "not probed")
            );
        });
    }

    function renderActivity(snapshot) {
        var activity = snapshot.activity;
        var node = state.root ? state.root.querySelector("[data-telemetry-activity]") : null;
        if (node) {
            node.removeAttribute("data-i18n");
            node.textContent = activity || t("monitoring-telemetry-no-traffic", "No live traffic recorded");
        }
        var dot = state.root ? state.root.querySelector("[data-telemetry-activity-dot]") : null;
        if (dot) dot.setAttribute("fill", activity ? "var(--id-success)" : "#64748b");
    }

    function evaluate(snapshot) {
        state.displayedSnapshot = snapshot;
        var metrics = snapshot.metrics || [];
        state.threshold = snapshot.freshness_threshold_seconds || state.threshold;
        var byId = {};
        metrics.forEach(function (sample) { byId[sample.id] = sample; });
        metrics.forEach(renderMetric);
        renderServices(snapshot.services);
        renderActivity(snapshot);

        var liveCore = CORE.filter(function (id) {
            return byId[id] && byId[id].status === "live";
        }).length;
        var anyKnown = metrics.some(function (sample) { return sample.status !== "unknown"; });
        var next;
        if (liveCore === CORE.length) {
            next = "live";
        } else if (anyKnown) {
            next = "stale";
        } else {
            next = "unknown";
        }
        setRootState(next);

        var stamp = formatTime(snapshot.generated_at) || state.lastOk;
        if (next === "live") {
            setStatus("live", t("monitoring-telemetry-live", "Live telemetry"), stamp);
        } else if (next === "stale") {
            setStatus("stale", t("monitoring-telemetry-stale", "Stale — showing the last sample"), stamp);
        } else {
            setStatus("unknown", t("monitoring-telemetry-unknown", "No samples yet"), stamp);
        }
        if (window.__gbLiveDrilldown && typeof window.__gbLiveDrilldown.refresh === "function") {
            window.__gbLiveDrilldown.refresh();
        }
    }

    // A failed poll is a state change like any other. While paused it must be
    // folded into the same coalesced queue as successful snapshots, so the
    // frozen view applies whichever state is latest only when it resumes.
    // The offline marker keeps its critical severity on that single apply.
    function offlinePayload() {
        return { __telemetryOffline: true };
    }

    function applyPayload(payload) {
        if (payload && payload.__telemetryOffline) {
            markOffline();
            return;
        }
        evaluate(payload);
    }

    function markOffline() {
        setRootState("offline");
        var stamp = state.lastOk ? formatTime(state.lastOk) : "";
        setStatus(
            "offline",
            t("monitoring-telemetry-offline", "Telemetry unavailable") + (stamp ? " — " + t("monitoring-telemetry-updated", "Updated") + " " + stamp : ""),
            stamp
        );
        var msg = state.root ? state.root.querySelector("[data-telemetry-activity]") : null;
        if (msg) {
            msg.removeAttribute("data-i18n");
            msg.textContent = t("monitoring-telemetry-offline", "Telemetry unavailable");
        }
        var core = state.root ? state.root.querySelector("[data-telemetry-core-status]") : null;
        if (core) core.textContent = t("monitoring-telemetry-unknown", "Unknown");
    }

    function stop() {
        if (state.timer) {
            clearInterval(state.timer);
            state.timer = null;
        }
        if (state.controller) {
            state.controller.abort();
            state.controller = null;
        }
        state.attached = false;
    }

    function poll() {
        if (!state.root || !state.root.isConnected) {
            stop();
            return;
        }
        if (document.hidden) return;
        if (state.controller) state.controller.abort();
        var controller = new AbortController();
        state.controller = controller;
        var timeout = setTimeout(function () { controller.abort(); }, REQUEST_TIMEOUT_MS);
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
                if (state.controller !== controller) return;
                if (!snapshot || snapshot.connection !== "connected") {
                    throw new Error("telemetry disconnected");
                }
                state.lastOk = snapshot.generated_at;
                if (live && live.isPaused()) state.compare && state.compare.offer(snapshot);
                if (live) live.offer(snapshot);
                else evaluate(snapshot);
                var core = state.root ? state.root.querySelector("[data-telemetry-core-status]") : null;
                if (core) core.textContent = t("monitoring-telemetry-live", "Live telemetry");
            })
            .catch(function (error) {
                if (state.controller !== controller) return;
                if (!state.root || !state.root.isConnected) return;
                // Paused views stay frozen: hold the offline transition in the
                // coalesced queue instead of mutating status now. On resume the
                // latest queued state (this warning or a newer snapshot) is the
                // one applied, so the critical warning is never hidden forever.
                if (live && live.isPaused()) {
                    if (state.compare) state.compare.markUnavailable();
                    live.offer(offlinePayload());
                    return;
                }
                markOffline();
            })
            .finally(function () {
                clearTimeout(timeout);
                if (state.controller === controller) state.controller = null;
            });
    }

    function bindRetry() {
        var retry = document.querySelector("#telemetry-status [data-telemetry-retry]");
        if (retry && !retry.dataset.bound) {
            retry.dataset.bound = "1";
            retry.addEventListener("click", poll);
        }
    }

    var root = document.getElementById("live-view");
    if (!root) return;
    if (state.root === root && state.attached) return;

    stop();
    state.root = root;
    var host = root.closest ? root.closest(".window-element, .window-element-glass, .window") : null;
    state.windowId = host && host.id ? String(host.id).replace(/^window-/, "") : "";
    state.attached = true;
    if (live) {
        live.destroy();
        live = null;
    }
    state.compare = window.GBTelemetryCompare ? window.GBTelemetryCompare.create({
        root: root,
        t: t,
        formatSample: formatSample,
        formatTime: formatTime
    }) : null;
    if (window.GBLiveUpdates) {
        live = window.GBLiveUpdates.create({
            root: root,
            pause: "#monitoring-pause-updates",
            pending: "#monitoring-pending",
            onApply: applyPayload,
            onPause: function () {
                if (state.compare) state.compare.captureBaseline(state.displayedSnapshot);
                setRootState("paused");
            },
            onResume: function () {
                if (state.compare) state.compare.clear();
                poll();
            }
        });
    } else if (state.compare) {
        state.compare.clear();
    }
    setRootState("unknown");
    bindRetry();
    state.poll = poll;
    poll();
    state.timer = setInterval(poll, POLL_MS);
    if (!state.listenersBound) {
        state.listenersBound = true;
        document.addEventListener("visibilitychange", function () {
            if (!document.hidden) poll();
        });
        document.addEventListener("gb-window-close", function (event) {
            var id = event.detail && event.detail.id;
            if (!id) return;
            // The manager removes the window element before it announces the
            // close, so the tracked id is the reliable detach signal. The
            // contains() check remains for hosts that dispatch first.
            if (state.windowId && id === state.windowId) {
                stop();
                return;
            }
            var body = state.root ? document.getElementById("window-body-" + id) : null;
            if (body && state.root && body.contains(state.root)) stop();
        });
        window.addEventListener("pagehide", stop);
        window.addEventListener("beforeunload", stop);
    }
})();
