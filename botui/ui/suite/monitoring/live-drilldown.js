"use strict";
// #3551 — per-tile drilldown for the Monitoring live view.
//
// A tile is a claim: value, source, moment. Clicking it opens the timestamped
// readings behind that claim, the status changes between them, the source trace
// that produced the current sample, and the actions an operator can take. A
// tile with no probe stays clickable and says so — it never invents a history.
(function () {
    var TILE_URL = "/api/monitoring/live/tile/";
    var REQUEST_TIMEOUT_MS = 5000;
    var SERVICE_TILE = {
        postgresql: "postgresql",
        qdrant: "qdrant",
        drive: "otterio",
        botmodels: "llm",
        cache: "valkey",
        vault: "vault"
    };
    var TILE_LABEL_KEY = {
        sessions: "monitoring-telemetry-sessions",
        messages: "monitoring-telemetry-messages",
        response_time: "monitoring-telemetry-avg-response",
        cpu: "monitoring-telemetry-cpu",
        memory: "monitoring-telemetry-memory",
        disk: "monitoring-telemetry-disk"
    };

    if (!window.__gbLiveDrilldown) {
        window.__gbLiveDrilldown = {
            root: null,
            panel: null,
            current: null,
            controller: null,
            bound: false,
            lastFocus: null
        };
    }
    var state = window.__gbLiveDrilldown;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function formatTime(value) {
        if (!value) return "—";
        var parsed = new Date(value);
        if (isNaN(parsed.getTime())) return String(value);
        return parsed.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    }

    function statusLabel(status) {
        return t("monitoring-tile-status-" + status, status);
    }

    function textLabel(text) {
        if (text === "running") return t("monitoring-telemetry-running", "Running");
        if (text === "stopped") return t("monitoring-telemetry-stopped", "Stopped");
        return text;
    }

    function stageLabel(stage) {
        return t("monitoring-tile-stage-" + stage, stage);
    }

    function readingValue(reading) {
        if (reading.value !== null && reading.value !== undefined) return String(reading.value);
        if (reading.text) return textLabel(reading.text);
        return "—";
    }

    function tileIdOf(node) {
        var tile = node.getAttribute("data-telemetry-tile");
        if (tile) return tile;
        var bar = node.getAttribute("data-telemetry-bar");
        if (bar) return bar === "gpu" ? null : bar;
        var service = node.getAttribute("data-service");
        return service ? SERVICE_TILE[service] || null : null;
    }

    function markDrillable() {
        if (!state.root) return;
        var nodes = state.root.querySelectorAll("[data-telemetry-tile], [data-telemetry-bar], [data-service]");
        Array.prototype.forEach.call(nodes, function (node) {
            if (!tileIdOf(node)) return;
            node.setAttribute("data-drillable", "1");
            node.setAttribute("tabindex", "0");
            node.setAttribute("role", "button");
            if (!node.getAttribute("aria-label")) {
                node.setAttribute("aria-label", t("monitoring-tile-open", "Open reading history"));
            }
        });
    }

    function resetList(list) {
        if (!list) return;
        var section = list.parentNode;
        Array.prototype.forEach.call(
            section.querySelectorAll(".telemetry-drilldown-empty"),
            function (note) { note.remove(); }
        );
        list.textContent = "";
    }

    function appendRow(list, time, detail, badgeText, badgeStatus) {
        if (!list) return;
        var row = document.createElement("li");
        var timeNode = document.createElement("span");
        timeNode.className = "drilldown-time";
        timeNode.textContent = time;
        var detailNode = document.createElement("span");
        detailNode.className = "drilldown-detail";
        detailNode.textContent = detail;
        var badge = document.createElement("span");
        badge.className = "drilldown-badge";
        if (badgeStatus) badge.setAttribute("data-status", badgeStatus);
        badge.textContent = badgeText;
        row.appendChild(timeNode);
        row.appendChild(detailNode);
        row.appendChild(badge);
        list.appendChild(row);
    }

    function emptyNote(list, text) {
        if (!list || !list.parentNode) return;
        var note = document.createElement("p");
        note.className = "telemetry-drilldown-empty";
        note.textContent = text;
        list.parentNode.appendChild(note);
    }

    function renderSummary(summary, panel) {
        var list = panel.querySelector("[data-drilldown-summary]");
        if (!list) return;
        list.textContent = "";
        var rows = [
            [t("monitoring-tile-count", "Readings"), String(summary.reading_count)],
            [statusLabel("live"), String(summary.live)],
            [statusLabel("stale"), String(summary.stale)],
            [statusLabel("unknown"), String(summary.unknown)],
            [statusLabel("offline"), String(summary.offline)]
        ];
        if (summary.sampled > 0) rows.push([statusLabel("sampled"), String(summary.sampled)]);
        if (summary.value_count > 0) {
            rows.push([t("monitoring-tile-min", "Minimum"), String(summary.min)]);
            rows.push([t("monitoring-tile-max", "Maximum"), String(summary.max)]);
            rows.push([t("monitoring-tile-avg", "Average"), Number(summary.average).toFixed(1)]);
        }
        rows.push([
            t("monitoring-tile-window", "Window"),
            Math.round(summary.window_seconds || 0) + "s"
        ]);
        rows.forEach(function (pair) {
            var term = document.createElement("dt");
            term.textContent = pair[0];
            var value = document.createElement("dd");
            value.textContent = pair[1];
            list.appendChild(term);
            list.appendChild(value);
        });
    }

    function renderReadings(readings, panel) {
        var list = panel.querySelector("[data-drilldown-readings]");
        resetList(list);
        if (!readings.length) {
            emptyNote(list, t("monitoring-tile-empty", "No readings recorded yet"));
            return;
        }
        readings.slice().reverse().forEach(function (reading) {
            appendRow(
                list,
                formatTime(reading.observed_at),
                readingValue(reading),
                statusLabel(reading.status),
                reading.status
            );
        });
    }

    function renderTransitions(transitions, panel) {
        var list = panel.querySelector("[data-drilldown-transitions]");
        resetList(list);
        if (!transitions.length) {
            emptyNote(list, t("monitoring-tile-none", "No status changes in this window"));
            return;
        }
        transitions.slice().reverse().forEach(function (change) {
            appendRow(
                list,
                formatTime(change.at),
                statusLabel(change.from) + " → " + statusLabel(change.to),
                statusLabel(change.to),
                change.to
            );
        });
    }

    function renderTrace(trace, panel) {
        var list = panel.querySelector("[data-drilldown-trace]");
        resetList(list);
        if (!trace.length) {
            emptyNote(list, t("monitoring-tile-empty", "No readings recorded yet"));
            return;
        }
        trace.forEach(function (step) {
            appendRow(list, formatTime(step.at), step.detail, stageLabel(step.stage), "");
        });
    }

    function openSuitePanel(target) {
        var link = document.querySelector('.monitoring-nav a[href="#' + target + '"]');
        if (link) {
            link.click();
            return;
        }
        window.location.assign("/monitoring");
    }

    function renderActions(actions, panel, data) {
        var host = panel.querySelector("[data-drilldown-actions]");
        if (!host) return;
        host.textContent = "";
        (actions || []).forEach(function (action) {
            var button = document.createElement("button");
            button.type = "button";
            button.setAttribute("data-drilldown-action", action.id);
            button.textContent = t(action.label_key, action.id);
            button.addEventListener("click", function () {
                if (action.id === "retry") {
                    if (window.__gbLiveTelemetry && typeof window.__gbLiveTelemetry.poll === "function") {
                        window.__gbLiveTelemetry.poll();
                    }
                    fetchTile(data.id);
                    return;
                }
                if (action.target) openSuitePanel(action.target);
            });
            host.appendChild(button);
        });
    }

    function setPanelState(panel, stateName, text) {
        panel.setAttribute("data-drilldown-state", stateName);
        var status = panel.querySelector("[data-drilldown-status]");
        if (status) status.textContent = text;
    }

    function render(data) {
        var panel = state.panel;
        if (!panel) return;
        var titleNode = panel.querySelector("[data-drilldown-title]");
        var labelKey = TILE_LABEL_KEY[data.id];
        if (titleNode) {
            titleNode.removeAttribute("data-i18n");
            titleNode.textContent = labelKey ? t(labelKey, data.label) : data.label;
        }

        var sample = data.sample;
        if (sample) {
            var observed = formatTime(sample.observed_at || data.generated_at);
            setPanelState(
                panel,
                sample.status,
                statusLabel(sample.status) + " · " + sample.source + " · " + observed
            );
        } else {
            setPanelState(panel, "unknown", t("monitoring-tile-unavailable", "No probe backs this tile"));
        }

        renderSummary({
            reading_count: data.summary.reading_count,
            value_count: data.summary.value_count,
            live: data.summary.live,
            stale: data.summary.stale,
            unknown: data.summary.unknown,
            offline: data.summary.offline,
            sampled: data.summary.sampled,
            min: data.summary.min,
            max: data.summary.max,
            average: data.summary.average,
            window_seconds: data.window_seconds
        }, panel);
        renderReadings(data.readings || [], panel);
        renderTransitions(data.transitions || [], panel);
        renderTrace(data.trace || [], panel);
        renderActions(data.actions, panel, data);
    }

    function renderFailure() {
        var panel = state.panel;
        if (!panel) return;
        setPanelState(panel, "unknown", t("monitoring-tile-load-failed", "Could not load the reading history"));
        renderReadings([], panel);
        renderTransitions([], panel);
        renderTrace([], panel);
        renderActions([], panel, { id: state.current });
    }

    function abort() {
        if (state.controller) {
            state.controller.abort();
            state.controller = null;
        }
    }

    function fetchTile(id) {
        if (!id) return;
        abort();
        state.current = id;
        var controller = new AbortController();
        state.controller = controller;
        var timeout = setTimeout(function () { controller.abort(); }, REQUEST_TIMEOUT_MS);
        fetch(TILE_URL + encodeURIComponent(id), {
            credentials: "same-origin",
            headers: { Accept: "application/json" },
            signal: controller.signal
        })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            })
            .then(function (data) {
                if (state.controller !== controller) return;
                if (data && data.id === state.current) render(data);
            })
            .catch(function (error) {
                if (state.controller !== controller) return;
                if (state.current === id) renderFailure();
            })
            .finally(function () {
                clearTimeout(timeout);
                if (state.controller === controller) state.controller = null;
            });
    }

    function refresh() {
        if (!state.current || !state.panel || state.panel.hidden) return;
        fetchTile(state.current);
    }

    function open(id, node) {
        var panel = state.panel;
        if (!panel || !id) return;
        state.lastFocus = node || document.activeElement;
        panel.hidden = false;
        var titleNode = panel.querySelector("[data-drilldown-title]");
        if (titleNode) {
            titleNode.removeAttribute("data-i18n");
            titleNode.textContent = t("monitoring-tile-title", "Reading history");
        }
        setPanelState(panel, "unknown", t("monitoring-telemetry-waiting", "Waiting for telemetry…"));
        renderSummary({
            reading_count: 0,
            value_count: 0,
            live: 0,
            stale: 0,
            unknown: 0,
            offline: 0,
            sampled: 0,
            min: null,
            max: null,
            average: null,
            window_seconds: 0
        }, panel);
        renderReadings([], panel);
        renderTransitions([], panel);
        renderTrace([], panel);
        renderActions([], panel, { id: id });
        var closeButton = panel.querySelector("[data-drilldown-close]");
        if (closeButton) closeButton.focus();
        fetchTile(id);
        panel.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }

    function close() {
        abort();
        if (!state.panel) return;
        state.panel.hidden = true;
        if (state.lastFocus && typeof state.lastFocus.focus === "function") state.lastFocus.focus();
        state.lastFocus = null;
    }

    function bind() {
        if (!state.root || state.bound) return;
        state.bound = true;
        state.root.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var node = target.closest("[data-drillable='1']");
            if (!node || !state.root.contains(node)) return;
            open(tileIdOf(node), node);
        });
        state.root.addEventListener("keydown", function (event) {
            if (event.key !== "Enter" && event.key !== " ") return;
            var target = event.target;
            if (!target || !target.getAttribute || target.getAttribute("data-drillable") !== "1") return;
            event.preventDefault();
            open(tileIdOf(target), target);
        });
        var panel = state.panel;
        if (panel) {
            var closeButton = panel.querySelector("[data-drilldown-close]");
            if (closeButton) closeButton.addEventListener("click", close);
        }
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape" && state.panel && !state.panel.hidden) close();
        });
        window.addEventListener("pagehide", abort);
    }

    var root = document.getElementById("live-view");
    if (!root) return;
    var panel = document.getElementById("telemetry-drilldown");
    if (state.root !== root) {
        state.root = root;
        state.panel = panel;
        state.bound = false;
    }
    state.refresh = refresh;
    if (window.__gbLiveDrilldown) window.__gbLiveDrilldown.refresh = refresh;
    markDrillable();
    bind();
})();
