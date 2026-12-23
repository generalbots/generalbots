"use strict";

function outlineT(key, fallback, params) {
    try {
        if (typeof window.gbT === "function") {
            var value = window.gbT(key, fallback, params);
            if (value != null && value !== "") return value;
        }
    } catch (error) { /* fall back to the bundled copy */ }
    return fallback == null ? key : String(fallback);
}

/* #3601 — Synchronized outline for the Vibe graph. The outline is built from
 * the same authorized `nodes`/`rawEdges` the canvas draws, so hidden objects
 * never appear. Selecting from the outline reveals the node without resetting
 * zoom, and following a link can be undone with Alt+Left. */
Object.assign(window.VibeGraph, {
    initOutline: function () {
        const host = document.getElementById('vibeGraphOutline');
        if (!host || !window.GBDiagramOutline) return;
        if (this.outline) return;
        this.outline = window.GBDiagramOutline.create({
            host: host,
            id: 'vibeGraphOutlineTree',
            title: outlineT('vibe-graph-outline-title', 'Diagram outline'),
            getModel: () => this.outlineModel(),
            linksFor: (id) => this.outlineLinks(id),
            onSelect: (id, source) => this.outlineSelect(id, source),
            onFollow: (id) => this.outlineFollow(id),
        });
        this.outlinePrevious = null;
        this.wireOutlineToggle();
        this.wrapOutlineSync();
        this.outline.refresh();
    },

    wireOutlineToggle: function () {
        const toggle = document.getElementById('vibeGraphOutlineToggle');
        const host = document.getElementById('vibeGraphOutline');
        if (!toggle || !host) return;
        toggle.addEventListener('click', () => {
            host.hidden = !host.hidden;
            toggle.setAttribute('aria-pressed', host.hidden ? 'false' : 'true');
        });
        toggle.setAttribute('aria-pressed', host.hidden ? 'false' : 'true');
    },

    outlineTypeLabel: function (type) {
        if (type === 'use_case') return outlineT('vibe-graph-legend-use-case', 'use case');
        if (type === 'run') return outlineT('vibe-graph-legend-run', 'run');
        if (type === 'tool') return outlineT('vibe-graph-legend-tool', 'tool');
        return outlineT('vibe-graph-outline-other', 'other');
    },

    outlineModel: function () {
        const nodes = this.nodes || [];
        const counts = {};
        nodes.forEach((node) => {
            const label = this.nodeLabel(node);
            counts[label] = (counts[label] || 0) + 1;
        });
        const order = ['use_case', 'run', 'tool'];
        const types = order.concat(nodes.map((n) => n.node_type)
            .filter((type) => order.indexOf(type) === -1));
        const groups = [];
        types.forEach((type) => {
            const members = nodes.filter((node) => node.node_type === type);
            if (!members.length) return;
            groups.push({
                id: 'g:type:' + type,
                label: this.outlineTypeLabel(type),
                type: 'group',
                children: members.map((node) => {
                    const label = this.nodeLabel(node);
                    const unique = counts[label] > 1 ? label + ' (' + String(node.id).slice(-6) + ')' : label;
                    return { id: node.id, label: unique, type: 'item', kind: this.outlineTypeLabel(node.node_type) };
                }),
            });
        });
        return {
            selectedId: this.selectedId,
            groups: groups.length ? [{
                id: 'g:vibe-diagram',
                label: outlineT('vibe-graph-outline-nodes', 'Nodes'),
                type: 'group',
                children: groups,
            }] : [],
        };
    },

    outlineLinks: function (nodeId) {
        const nodes = this.nodes || [];
        const edges = this.rawEdges || [];
        const byId = {};
        nodes.forEach((node) => { byId[node.id] = node; });
        const toLink = (edge, index, outgoing) => {
            const otherId = outgoing ? edge.target : edge.source;
            const other = byId[otherId];
            return {
                id: 'edge:' + index + ':' + (outgoing ? 'out' : 'in'),
                label: edge.relationship || edge.label || outlineT('outline-link', 'link'),
                targetId: otherId,
                targetLabel: other ? this.nodeLabel(other) : String(otherId) + ' ' + outlineT('outline-unavailable', 'unavailable'),
                available: !!other,
            };
        };
        return {
            outgoing: edges.map((edge, index) => (edge.source === nodeId ? toLink(edge, index, true) : null)).filter(Boolean),
            incoming: edges.map((edge, index) => (edge.target === nodeId ? toLink(edge, index, false) : null)).filter(Boolean),
        };
    },

    outlineSelect: function (id, source) {
        const node = (this.nodes || []).find((item) => item.id === id);
        if (!node) return;
        if (source === 'back' && this.outlinePrevious && this.outlinePrevious.id === id) {
            this.selectNode(node);
            this.view = Object.assign({}, this.outlinePrevious.view);
            this.render();
            this.updateStatus();
            this.outlinePrevious = null;
            return;
        }
        this.selectNode(node);
        this.revealNode(node);
    },

    outlineFollow: function (id) {
        const node = (this.nodes || []).find((item) => item.id === id);
        if (!node) return;
        this.outlinePrevious = { id: this.selectedId, view: Object.assign({}, this.view) };
        this.selectNode(node);
        this.revealNode(node);
        this.outline.setSelected(node.id);
    },

    revealNode: function (node) {
        if (!this.canvas || !node) return;
        const k = this.view.k;
        this.view.x = this.canvas.width / 2 - node.x * k;
        this.view.y = this.canvas.height / 2 - node.y * k;
        this.render();
        this.updateStatus();
    },

    wrapOutlineSync: function () {
        if (this.__outlineWrapped) return;
        this.__outlineWrapped = true;
        const select = this.selectNode;
        this.selectNode = function (node) {
            select.call(this, node);
            if (this.outline) this.outline.setSelected(this.selectedId);
        };
        const loadGraph = this.loadGraph;
        this.loadGraph = function (useCase) {
            const result = loadGraph.call(this, useCase);
            if (this.outline) Promise.resolve(result).then(() => this.outline.refresh());
            return result;
        };
        const loadRun = this.loadRunGraph;
        this.loadRunGraph = function (runId) {
            const result = loadRun.call(this, runId);
            if (this.outline) Promise.resolve(result).then(() => this.outline.refresh());
            return result;
        };
    },
});

function initVibeGraphOutline() {
    if (window.VibeGraph && window.VibeGraph.canvas && window.VibeGraph.initOutline) {
        window.VibeGraph.initOutline();
    }
}

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initVibeGraphOutline);
} else {
    initVibeGraphOutline();
}
