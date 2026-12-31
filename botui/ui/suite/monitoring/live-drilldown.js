"use strict";
// #3551 — per-tile drilldown for the Monitoring live view.
// A tile is a claim: value, source, moment. Clicking it opens the timestamped
// readings behind that claim, status changes, source trace and actions.
(function () {
    var TILE_URL = "/api/monitoring/live/tile/";
    var REQUEST_TIMEOUT_MS = 5000;
    var SERVICE_TILE = { postgresql: "postgresql", qdrant: "qdrant", drive: "otterio", botmodels: "llm", cache: "valkey", vault: "vault" };
    var TILE_LABEL_KEY = {
        sessions: "monitoring-telemetry-sessions", messages: "monitoring-telemetry-messages",
        response_time: "monitoring-telemetry-avg-response", cpu: "monitoring-telemetry-cpu",
        memory: "monitoring-telemetry-memory", disk: "monitoring-telemetry-disk"
    };
    var registry = window.__gbLiveDrilldownRegistry;
    if (!registry) { registry = { owners: [], nextId: 0, active: null }; window.__gbLiveDrilldownRegistry = registry; }
    function ownerForRoot(root) {
        for (var i = 0; i < registry.owners.length; i += 1) {
            if (registry.owners[i].state.root === root) return registry.owners[i];
        }
        return null;
    }
    function lastOwner() { return registry.owners.length ? registry.owners[registry.owners.length - 1] : null; }
    function activeOwner() {
        var shared = window.__gbLiveDrilldown;
        if (shared && shared.__root) return ownerForRoot(shared.__root);
        if (registry.active && registry.owners.indexOf(registry.active) !== -1) return registry.active;
        return lastOwner();
    }
    function dropOwner(owner) {
        var index = registry.owners.indexOf(owner);
        if (index !== -1) registry.owners.splice(index, 1);
    }
    function ensureShared() {
        var shared = window.__gbLiveDrilldown;
        if (!shared || typeof shared.refresh !== "function") {
            shared = window.__gbLiveDrilldown = { root: null, panel: null, current: null, controller: null, bound: false, lastFocus: null, refresh: null };
        }
        ["root", "panel", "current", "controller", "bound", "lastFocus"].forEach(function (name) {
            if (typeof Object.defineProperty !== "function") return;
            try {
                Object.defineProperty(shared, name, {
                    configurable: true, enumerable: true,
                    get: function () { var owner = activeOwner(); return owner ? owner.state[name] : null; },
                    set: function (value) { var owner = activeOwner(); if (owner) owner.state[name] = value; }
                });
            } catch (error) { /* older host */ }
        });
        return shared;
    }
    function t(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }
    function formatTime(value) {
        if (!value) return "—";
        var parsed = new Date(value);
        return isNaN(parsed.getTime()) ? String(value) : parsed.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    }
    function statusLabel(status) { return t("monitoring-tile-status-" + status, status); }
    function textLabel(text) { if (text === "running") return t("monitoring-telemetry-running", "Running"); if (text === "stopped") return t("monitoring-telemetry-stopped", "Stopped"); return text; }
    function stageLabel(stage) { return t("monitoring-tile-stage-" + stage, stage); }
    function readingValue(reading) { if (reading.value !== null && reading.value !== undefined) return String(reading.value); return reading.text ? textLabel(reading.text) : "—"; }
    function formatAverage(value) {
        if (value === null || value === undefined || value === "") return "—";
        var number = Number(value);
        return Number.isFinite(number) ? number.toFixed(1) : "—";
    }
    function tileIdOf(node) {
        var tile = node.getAttribute("data-telemetry-tile");
        if (tile) return tile;
        var bar = node.getAttribute("data-telemetry-bar");
        if (bar) return bar === "gpu" ? null : bar;
        var service = node.getAttribute("data-service");
        return service ? SERVICE_TILE[service] || null : null;
    }
    function scopeOf(root) {
        var host = root && typeof root.closest === "function"
            ? root.closest(".window-element, .window-element-glass, .window, .monitoring-container") : null;
        return host || document;
    }
    function scopedById(root, id) {
        var scope = root ? scopeOf(root) : document;
        var local = scope && scope !== document && typeof scope.querySelector === "function" ? scope.querySelector("#" + id) : null;
        if (local) return local;
        var found = document && typeof document.getElementById === "function" ? document.getElementById(id) : null;
        return found || (root && typeof root.querySelector === "function" ? root.querySelector("#" + id) : null);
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
    function markDrillable(state) {
        if (!state.root) return;
        var nodes = state.root.querySelectorAll("[data-telemetry-tile], [data-telemetry-bar], [data-service]");
        Array.prototype.forEach.call(nodes, function (node) {
            if (!tileIdOf(node)) return;
            node.setAttribute("data-drillable", "1"); node.setAttribute("tabindex", "0"); node.setAttribute("role", "button");
            if (!node.getAttribute("aria-label")) node.setAttribute("aria-label", t("monitoring-tile-open", "Open reading history"));
        });
    }
    function resetList(list) {
        if (!list) return;
        var section = list.parentNode;
        Array.prototype.forEach.call(section.querySelectorAll(".telemetry-drilldown-empty"), function (note) { note.remove(); });
        list.textContent = "";
    }
    function appendRow(list, time, detail, badgeText, badgeStatus) {
        if (!list) return;
        var row = document.createElement("li"); var timeNode = document.createElement("span");
        timeNode.className = "drilldown-time"; timeNode.textContent = time;
        var detailNode = document.createElement("span");
        detailNode.className = "drilldown-detail"; detailNode.textContent = detail;
        var badge = document.createElement("span");
        badge.className = "drilldown-badge";
        if (badgeStatus) badge.setAttribute("data-status", badgeStatus);
        badge.textContent = badgeText;
        row.appendChild(timeNode); row.appendChild(detailNode); row.appendChild(badge); list.appendChild(row);
    }
    function emptyNote(list, text) {
        if (!list || !list.parentNode) return;
        var note = document.createElement("p");
        note.className = "telemetry-drilldown-empty"; note.textContent = text; list.parentNode.appendChild(note);
    }
    function renderSummary(summary, panel) {
        var list = panel.querySelector("[data-drilldown-summary]");
        if (!list) return;
        list.textContent = "";
        var rows = [
            [t("monitoring-tile-count", "Readings"), String(summary.reading_count)],
            [statusLabel("live"), String(summary.live)], [statusLabel("stale"), String(summary.stale)],
            [statusLabel("unknown"), String(summary.unknown)], [statusLabel("offline"), String(summary.offline)]
        ];
        if (summary.sampled > 0) rows.push([statusLabel("sampled"), String(summary.sampled)]);
        if (summary.value_count > 0) {
            rows.push([t("monitoring-tile-min", "Minimum"), String(summary.min)]);
            rows.push([t("monitoring-tile-max", "Maximum"), String(summary.max)]);
            rows.push([t("monitoring-tile-avg", "Average"), formatAverage(summary.average)]);
        }
        rows.push([t("monitoring-tile-window", "Window"), Math.round(summary.window_seconds || 0) + "s"]);
        rows.forEach(function (pair) {
            var term = document.createElement("dt"); term.textContent = pair[0]; var value = document.createElement("dd"); value.textContent = pair[1];
            list.appendChild(term); list.appendChild(value);
        });
    }
    function renderReadings(readings, panel) {
        var list = panel.querySelector("[data-drilldown-readings]");
        resetList(list);
        if (!readings.length) { emptyNote(list, t("monitoring-tile-empty", "No readings recorded yet")); return; }
        readings.slice().reverse().forEach(function (reading) {
            appendRow(list, formatTime(reading.observed_at), readingValue(reading), statusLabel(reading.status), reading.status);
        });
    }
    function renderTransitions(transitions, panel) {
        var list = panel.querySelector("[data-drilldown-transitions]");
        resetList(list);
        if (!transitions.length) { emptyNote(list, t("monitoring-tile-none", "No status changes in this window")); return; }
        transitions.slice().reverse().forEach(function (change) {
            appendRow(list, formatTime(change.at), statusLabel(change.from) + " → " + statusLabel(change.to), statusLabel(change.to), change.to);
        });
    }
    function renderTrace(trace, panel) {
        var list = panel.querySelector("[data-drilldown-trace]");
        resetList(list);
        if (!trace.length) { emptyNote(list, t("monitoring-tile-empty", "No readings recorded yet")); return; }
        trace.forEach(function (step) { appendRow(list, formatTime(step.at), step.detail, stageLabel(step.stage), ""); });
    }
    function renderMarkers(panel, data) { if (window.GBDrilldownMarkers && typeof window.GBDrilldownMarkers.render === "function") window.GBDrilldownMarkers.render(panel, data); }
    function openSuitePanel(target) {
        var link = document.querySelector('.monitoring-nav a[href="#' + target + '"]');
        if (link) { link.click(); return; }
        window.location.assign("/monitoring");
    }
    function renderActions(state, actions, panel, data) {
        var host = panel.querySelector("[data-drilldown-actions]");
        if (!host) return;
        host.textContent = "";
        (actions || []).forEach(function (action) {
            var button = document.createElement("button");
            button.type = "button"; button.setAttribute("data-drilldown-action", action.id);
            button.textContent = t(action.label_key, action.id);
            button.addEventListener("click", function () {
                if (state.disposed || !state.attached) return;
                if (action.id === "retry") {
                    if (window.__gbLiveTelemetry && typeof window.__gbLiveTelemetry.poll === "function") {
                        window.__gbLiveTelemetry.__root = state.root;
                        window.__gbLiveTelemetry.poll();
                        window.__gbLiveTelemetry.__root = null;
                    }
                    fetchTile(state, data.id); return;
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
    function render(state, data) {
        var panel = state.panel;
        if (!panel) return;
        var titleNode = panel.querySelector("[data-drilldown-title]");
        var labelKey = TILE_LABEL_KEY[data.id];
        if (titleNode) { titleNode.removeAttribute("data-i18n"); titleNode.textContent = labelKey ? t(labelKey, data.label) : data.label; }
        var sample = data.sample;
        if (sample) {
            var observed = formatTime(sample.observed_at || data.generated_at);
            setPanelState(panel, sample.status, statusLabel(sample.status) + " · " + sample.source + " · " + observed);
        } else setPanelState(panel, "unknown", t("monitoring-tile-unavailable", "No probe backs this tile"));
        renderSummary({
            reading_count: data.summary.reading_count, value_count: data.summary.value_count, live: data.summary.live,
            stale: data.summary.stale, unknown: data.summary.unknown, offline: data.summary.offline,
            sampled: data.summary.sampled, min: data.summary.min, max: data.summary.max,
            average: data.summary.average, window_seconds: data.window_seconds
        }, panel);
        renderReadings(data.readings || [], panel);
        renderTransitions(data.transitions || [], panel);
        renderMarkers(panel, data);
        if (window.GBMonitoringFixtureActivity) {
            window.GBMonitoringFixtureActivity.render(panel, data.fixture_activity);
        }
        renderTrace(data.trace || [], panel);
        renderActions(state, data.actions, panel, data);
    }
    function renderFailure(state) {
        var panel = state.panel;
        if (!panel) return;
        setPanelState(panel, "unknown", t("monitoring-tile-load-failed", "Could not load the reading history"));
        renderReadings([], panel); renderTransitions([], panel); renderMarkers(panel, {}); renderTrace([], panel);
        if (window.GBMonitoringFixtureActivity) window.GBMonitoringFixtureActivity.render(panel, null);
        renderActions(state, [], panel, { id: state.current });
    }
    function abortTile(state) {
        state.requestId += 1;
        if (state.timeoutId) { clearTimeout(state.timeoutId); state.timeoutId = null; }
        if (state.controller) { state.controller.abort(); state.controller = null; }
    }
    function fetchTile(state, id) {
        if (!id || state.disposed || !state.attached || !state.root || !state.root.isConnected) return;
        var owner = ownerForRoot(state.root);
        if (owner) registry.active = owner;
        abortTile(state);
        state.current = id;
        var controller = new AbortController();
        var requestId = ++state.requestId;
        var ownerId = state.ownerId;
        state.controller = controller;
        var timeout = setTimeout(function () {
            if (state.ownerId === ownerId && state.controller === controller && state.requestId === requestId) controller.abort();
        }, REQUEST_TIMEOUT_MS);
        state.timeoutId = timeout;
        fetch(TILE_URL + encodeURIComponent(id), { credentials: "same-origin", headers: { Accept: "application/json" }, signal: controller.signal })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            })
            .then(function (data) {
                if (state.disposed || !state.attached) return;
                if (state.ownerId !== ownerId || state.requestId !== requestId || state.controller !== controller) return;
                if (!state.panel || !state.root || !state.root.isConnected) return;
                if (data && data.id === state.current) render(state, data);
            })
            .catch(function (error) {
                if (state.disposed || !state.attached) return;
                if (state.ownerId !== ownerId || state.requestId !== requestId || state.controller !== controller) return;
                if (state.current === id) renderFailure(state);
            })
            .finally(function () {
                if (state.timeoutId === timeout) { clearTimeout(timeout); state.timeoutId = null; } if (state.controller === controller && state.requestId === requestId) state.controller = null;
            });
    }
    function openSelected(state, id, node) {
        var panel = state.panel;
        if (!panel || !id || state.disposed || !state.attached) return;
        state.lastFocus = node || document.activeElement;
        panel.hidden = false;
        var titleNode = panel.querySelector("[data-drilldown-title]");
        if (titleNode) { titleNode.removeAttribute("data-i18n"); titleNode.textContent = t("monitoring-tile-title", "Reading history"); }
        setPanelState(panel, "unknown", t("monitoring-telemetry-waiting", "Waiting for telemetry…"));
        renderSummary({
            reading_count: 0, value_count: 0, live: 0, stale: 0, unknown: 0, offline: 0,
            sampled: 0, min: null, max: null, average: null, window_seconds: 0
        }, panel);
        renderReadings([], panel); renderTransitions([], panel); renderMarkers(panel, {}); renderTrace([], panel); renderActions(state, [], panel, { id: id });
        var closeButton = panel.querySelector("[data-drilldown-close]");
        if (closeButton) closeButton.focus();
        fetchTile(state, id);
        if (typeof panel.scrollIntoView === "function") panel.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
    function closeSelected(state) {
        abortTile(state);
        if (!state.panel) return;
        state.panel.hidden = true;
        if (state.lastFocus && typeof state.lastFocus.focus === "function") state.lastFocus.focus();
        state.lastFocus = null;
    }
    function refresh() {
        var shared = window.__gbLiveDrilldown;
        var owner = shared && shared.__root ? ownerForRoot(shared.__root) : activeOwner();
        if (owner && typeof owner.refresh === "function") owner.refresh();
    }
    function unbind(state) {
        var listeners = state.listeners;
        state.listeners = null;
        state.bound = false;
        if (state.closeButton && state.closeClick && typeof state.closeButton.removeEventListener === "function") {
            state.closeButton.removeEventListener("click", state.closeClick);
        }
        state.closeButton = null; state.closeClick = null;
        if (!listeners) return;
        if (state.root && typeof state.root.removeEventListener === "function") {
            state.root.removeEventListener("click", listeners.rootClick);
            state.root.removeEventListener("keydown", listeners.rootKeydown);
        }
        if (document && typeof document.removeEventListener === "function") {
            document.removeEventListener("keydown", listeners.docKeydown);
            document.removeEventListener("gb-window-close", listeners.close);
        }
        if (window && typeof window.removeEventListener === "function") {
            window.removeEventListener("pagehide", listeners.pagehide);
        }
    }
    function bind(state, disposeOwner) {
        if (!state.root || state.bound) return;
        state.bound = true;
        var root = state.root;
        var listeners = {
            rootClick: function (event) {
                if (state.disposed || !state.attached) return;
                var target = event.target;
                if (!target || typeof target.closest !== "function") return;
                var node = target.closest("[data-drillable='1']");
                if (!node || !state.root || !state.root.contains(node)) return;
                openSelected(state, tileIdOf(node), node);
            },
            rootKeydown: function (event) {
                if (state.disposed || !state.attached) return;
                if (event.key !== "Enter" && event.key !== " ") return;
                var target = event.target;
                if (!target || !target.getAttribute || target.getAttribute("data-drillable") !== "1") return;
                event.preventDefault();
                openSelected(state, tileIdOf(target), target);
            },
            docKeydown: function (event) {
                if (state.disposed || !state.attached) return;
                if (event.key === "Escape" && state.panel && !state.panel.hidden) closeSelected(state);
            },
            close: function (event) {
                if (state.disposed || !state.attached) return;
                var id = event && event.detail && event.detail.id;
                if (!id) return;
                if (state.windowId && id === state.windowId) {
                    if (typeof disposeOwner === "function") disposeOwner();
                    return;
                }
                var body = document.getElementById ? document.getElementById("window-body-" + id) : null;
                if (body && state.root && typeof body.contains === "function" && body.contains(state.root)) {
                    if (typeof disposeOwner === "function") disposeOwner();
                }
            },
            pagehide: disposeOwner
        };
        state.listeners = listeners;
        root.addEventListener("click", listeners.rootClick);
        root.addEventListener("keydown", listeners.rootKeydown);
        var panel = state.panel;
        if (panel) {
            var closeButton = panel.querySelector("[data-drilldown-close]");
            if (closeButton) {
                state.closeButton = closeButton; state.closeClick = function () { closeSelected(state); };
                closeButton.addEventListener("click", state.closeClick);
            }
        }
        if (document && typeof document.addEventListener === "function") {
            document.addEventListener("keydown", listeners.docKeydown); document.addEventListener("gb-window-close", listeners.close);
        }
        if (window && typeof window.addEventListener === "function") window.addEventListener("pagehide", listeners.pagehide);
    }
    function createOwner(root) {
        var owner = { state: null, refresh: null, dispose: null };
        var state = {
            ownerId: ++registry.nextId, root: root, panel: null, current: null, controller: null, requestId: 0,
            timeoutId: null, attached: false, disposed: false, bound: false, lastFocus: null,
            windowId: "", instanceKey: "", offDispose: null, listeners: null, closeButton: null, closeClick: null
        };
        function refreshSelected() {
            if (!state.current || !state.panel || state.panel.hidden) return;
            if (state.disposed || !state.attached) return;
            fetchTile(state, state.current);
        }
        function dispose() {
            if (state.disposed) return;
            state.disposed = true;
            abortTile(state);
            unbind(state);
            if (state.panel) state.panel.hidden = true;
            if (typeof state.offDispose === "function") { state.offDispose(); state.offDispose = null; }
            var shared = window.__gbLiveDrilldown;
            if (shared && shared.__root === root) shared.__root = null;
            state.current = null; state.lastFocus = null; state.panel = null;
            var previousRoot = state.root;
            state.root = null; state.attached = false;
            dropOwner(owner);
            if (registry.active === owner) registry.active = null;
            if (previousRoot) root = null;
        }
        function attach(panel) {
            if (state.root === root && state.attached) return;
            state.disposed = false; state.attached = true; state.bound = false;
            state.current = null; state.lastFocus = null; state.panel = panel;
            state.requestId += 1;
            state.windowId = windowIdOf(root);
            state.instanceKey = instanceKeyFor(root);
            registry.active = owner;
            markDrillable(state);
            bind(state, dispose);
            if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function" && state.instanceKey) {
                state.offDispose = window.GBAppLifecycle.onDispose(state.instanceKey, dispose);
            }
        }
        owner.state = state; owner.refresh = refreshSelected; owner.dispose = dispose; owner.attach = attach;
        return owner;
    }
    function attachRoot(candidate) {
        if (!candidate) return;
        var existing = ownerForRoot(candidate);
        if (existing && existing.state.root === candidate && existing.state.attached) return;
        if (existing) existing.dispose();
        var owner = createOwner(candidate);
        registry.owners.push(owner);
        owner.attach(scopedById(candidate, "telemetry-drilldown"));
    }
    ensureShared();
    if (window.__gbLiveDrilldown) window.__gbLiveDrilldown.refresh = refresh;
    registry.owners.slice(0).forEach(function (owner) {
        if (!owner.state.root || !owner.state.root.isConnected) owner.dispose();
    });
    var roots = [];
    if (document.querySelectorAll) {
        var found = document.querySelectorAll("#live-view");
        for (var i = 0; i < found.length; i += 1) { if (found[i]) roots.push(found[i]); }
    }
    if (!roots.length && document.getElementById) { var single = document.getElementById("live-view"); if (single) roots.push(single); }
    for (var j = 0; j < roots.length; j += 1) attachRoot(roots[j]);
})();
