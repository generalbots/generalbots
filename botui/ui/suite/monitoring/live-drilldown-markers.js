"use strict";
// #4756 — render SLO, cost and deploy markers returned by the tile drilldown.
// Markers are fixture data, not measurements: keep their value, target, detail
// and timestamp visible, and localize the kind and status labels.
(function () {
    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }
    function formatTime(value) {
        if (!value) return "—";
        var parsed = new Date(value);
        return isNaN(parsed.getTime())
            ? String(value)
            : parsed.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    }
    function kindLabel(kind) {
        return t("monitoring-marker-" + kind, kind);
    }
    function statusLabel(status) {
        return t("monitoring-marker-status-" + status, status);
    }
    function detailFor(marker) {
        var parts = [kindLabel(marker.kind)];
        if (marker.value) parts.push(String(marker.value));
        if (marker.target) parts.push(t("monitoring-marker-target", "Target") + " " + marker.target);
        if (marker.detail) parts.push(String(marker.detail));
        return parts.join(" · ");
    }
    function clear(list) {
        if (!list || !list.parentNode) return;
        var section = list.parentNode;
        Array.prototype.forEach.call(section.querySelectorAll(".telemetry-drilldown-empty"), function (note) {
            note.remove();
        });
        list.textContent = "";
    }
    function render(panel, data) {
        var list = panel ? panel.querySelector("[data-drilldown-markers]") : null;
        if (!list) return;
        clear(list);
        var markers = (data && data.markers) || [];
        if (!markers.length) {
            var note = document.createElement("p");
            note.className = "telemetry-drilldown-empty";
            note.textContent = t("monitoring-tile-marker-empty", "No SLO, cost or deploy marker in this window");
            if (list.parentNode) list.parentNode.appendChild(note);
            return;
        }
        if (markers.some(function (marker) { return marker.source === "monitoring fixture"; })) {
            var fixtureNote = document.createElement("li");
            fixtureNote.className = "telemetry-drilldown-fixture-note";
            fixtureNote.textContent = t("monitoring-tile-marker-fixture-note",
                "Sample markers are illustrative and are not live measurements.");
            list.appendChild(fixtureNote);
        }
        markers.forEach(function (marker) {
            var row = document.createElement("li");
            var timeNode = document.createElement("span");
            timeNode.className = "drilldown-time";
            timeNode.textContent = formatTime(marker.at);
            var detailNode = document.createElement("span");
            detailNode.className = "drilldown-detail";
            detailNode.textContent = detailFor(marker);
            var badge = document.createElement("span");
            badge.className = "drilldown-badge";
            badge.setAttribute("data-status", marker.status || "info");
            badge.textContent = statusLabel(marker.status || "info");
            row.appendChild(timeNode);
            row.appendChild(detailNode);
            row.appendChild(badge);
            list.appendChild(row);
        });
    }
    window.GBDrilldownMarkers = { render: render };
})();
