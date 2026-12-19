(function () {
    "use strict";
    var V = window.VibeDesign;

    var canvasId = null;
    var loadedProject = null;
    var saveTimer = null;
    var loadGeneration = 0;

    function escSvg(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    function svgFromZones(zones, title) {
        var cols = ["Web", "App", "API", "Data"];
        var colors = { Web: "var(--id-hl-function)", App: "var(--id-success-text)", API: "var(--id-warn)", Data: "var(--id-accent)" };
        var h = "";
        cols.forEach(function (col, i) {
            var z = (zones || []).find(function (x) { return String(x && x.name).toLowerCase() === String(col).toLowerCase(); });
            var items = (z && z.items) || [];
            if (!items.length) items = [col.toLowerCase()];
            var x = 40 + i * 225;
            h += '<rect x="' + x + '" y="70" width="185" height="340" rx="12" fill="#ffffff" stroke="' + colors[col] + '" stroke-width="2"/>';
            h += '<text x="' + (x + 16) + '" y="98" font-family="system-ui" font-size="16" font-weight="700" fill="' + colors[col] + '">' + col + "</text>";
            var y = 130;
            items.slice(0, 5).forEach(function (item) {
                h += '<rect x="' + (x + 14) + '" y="' + (y - 14) + '" width="157" height="22" rx="6" fill="#f1f5f9"/>';
                h += '<text x="' + (x + 24) + '" y="' + y + '" font-family="monospace" font-size="11" fill="#334155">' + escSvg(item) + "</text>";
                y += 32;
            });
        });
        return '<svg viewBox="0 0 960 520" xmlns="http://www.w3.org/2000/svg">' +
            '<rect x="16" y="20" width="928" height="480" rx="14" fill="#f8fafc" stroke="#cbd5e1"/>' +
            '<text x="40" y="48" font-family="system-ui" font-size="16" font-weight="700" fill="#0f172a">' + escSvg(title || "Architecture") + "</text>" +
            h + "</svg>";
    }

    function normalizeGenerated(parsed) {
        if (!parsed || !parsed.generated || typeof parsed.generated !== "object") return parsed;
        var generated = parsed.generated;
        if (Array.isArray(generated.zones) && generated.zones.length) {
            generated.svg = svgFromZones(generated.zones, generated.title || parsed.title || "Architecture");
        }
        return parsed;
    }

    function readProjectDraw(pid) {
        return V.api("/api/vibe/projects/" + encodeURIComponent(pid) +
            "/files/content?path=" + encodeURIComponent("project.draw"), { method: "GET", headers: {} })
            .then(function (d) {
                var text = d && d.content;
                if (!text) throw new Error("no project.draw yet");
                var parsed = JSON.parse(text);
                if (!parsed || parsed.kind !== "vibe-design") throw new Error("not a vibe design file");
                return normalizeGenerated(parsed);
            });
    }

    function writeProjectDraw(pid, content) {
        return V.api("/api/vibe/projects/" + encodeURIComponent(pid) + "/files",
            { method: "POST", body: JSON.stringify({ path: "project.draw", content: JSON.stringify(content, null, 2) }) });
    }

    function loadCanvas() {
        var project = V.projectKey();
        if (loadedProject === project) return;
        loadedProject = project;
        canvasId = null;
        var generation = ++loadGeneration;
        V.setStatus("Loading…");
        var pid = V.projectId();

        var fallbackCanvases = function () {
            V.api("/api/vibe/canvases", { method: "GET", headers: {} }).then(function (data) {
                if (generation !== loadGeneration) return;
                var rows = data.canvases || [];
                var match = rows.filter(function (row) {
                    return String(row.project || "") === project && row.content && row.content.kind === "vibe-design";
                }).sort(function (a, b) { return String(b.updated_at).localeCompare(String(a.updated_at)); })[0];
                if (match) {
                    canvasId = match.canvas_id;
                    V.applyContent(normalizeGenerated(match.content));
                } else {
                    V.state = { elements: [], connectors: [], generated: null };
                }
                V.render();
                // A missing or unreadable project.draw never implies permission
                // to create or replace it. The explicit Generate action owns creation.
                V.setStatus(match ? "Saved" : "");
            }).catch(function (error) {
                if (generation === loadGeneration) V.setStatus("Local changes only: " + error.message);
            });
        };

        if (!pid) { fallbackCanvases(); return; }
        readProjectDraw(pid).then(function (parsed) {
            if (generation !== loadGeneration) return;
            V.applyContent(parsed);
            V.render();
            V.setStatus("Saved · project.draw ✓");
        }).catch(fallbackCanvases);
    }

    function scheduleSave() {
        V.setStatus("Unsaved");
        clearTimeout(saveTimer);
        saveTimer = setTimeout(saveCanvas, 500);
    }

    function saveCanvas() {
        var content = { kind: "vibe-design", version: 2, elements: V.state.elements, connectors: V.state.connectors, generated: V.state.generated };

        var request = canvasId
            ? V.api("/api/vibe/canvases/" + encodeURIComponent(canvasId), { method: "PUT", body: JSON.stringify({ content: content }) })
            : V.api("/api/vibe/canvases", { method: "POST", body: JSON.stringify({ title: "Vibe Design", project: V.projectKey(), content: content }) });
        V.setStatus("Saving…");
        request.then(function (data) {
            if (data.canvas) canvasId = data.canvas.canvas_id;
            var pid = V.projectId();
            if (!pid) { V.setStatus("Saved"); return; }
            writeProjectDraw(pid, content)
                .then(function () { V.setStatus("Saved · project.draw ✓"); })
                .catch(function () { V.setStatus("Saved"); });
        }).catch(function (error) { V.setStatus("Save failed: " + error.message); });
    }

    function init() {
        document.querySelectorAll("#vibeDesignSurface").forEach(function (surface) {
            if (!surface || surface.dataset.ready === "1") return;
            surface.dataset.ready = "1";
            surface.addEventListener("pointerdown", V.onPointerDown);
            surface.addEventListener("pointermove", V.onPointerMove);
            surface.addEventListener("pointerup", V.onPointerUp);
            surface.addEventListener("pointercancel", V.onPointerUp);
        });
        document.addEventListener("click", function (event) {
            var toolButton = event.target.closest("[data-vibe-tool]");
            if (toolButton) V.activate(toolButton.getAttribute("data-vibe-tool"));
            if (event.target.closest("[data-vibe-mode='flow']")) V.setMode("flow");
            if (event.target.closest("[data-vibe-zoom-reset]")) {
                vibeZoomLevel = 100; vibeSetZoom(0);
            }
            if (event.target.closest("[data-vibe-canvas-clear]")) {
                const doClear = function () {
                    V.state = { elements: [], connectors: [], generated: V.state.generated };

                    V.selectedId = null;
                    V.render();
                    scheduleSave();
                };
                if (window.WindowManager && window.WindowManager.confirmFloating) {
                    window.WindowManager.confirmFloating(
                        "Clear canvas",
                        "Clear all design elements?",
                        doClear,
                        null
                    );
                } else if (window.GBModal && typeof window.GBModal.confirm === "function") {
                    window.GBModal.confirm("Clear all design elements?", "Clear canvas", doClear, function () {});
                }
            }
        });
        var wheelHost = V.visEl("vibeCanvas");
        if (wheelHost) wheelHost.addEventListener("wheel", function (event) {
            if (!event.ctrlKey) return;
            event.preventDefault();
            vibeSetZoom(event.deltaY < 0 ? 1 : -1);
        }, { passive: false });
        document.addEventListener("gb:vibe-project", function () {
            loadedProject = null;
            loadCanvas();
        });
    }

    V.load = loadCanvas;
    V.scheduleSave = scheduleSave;
    V.saveSoon = scheduleSave;
    V.writeProjectDraw = writeProjectDraw;
    V.init = init;
})();
