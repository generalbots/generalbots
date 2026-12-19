(function () {
    "use strict";
    /*
     * #3498 — snapping and drag preview in world space.
     *
     * The screen tolerance is fixed (6 px) and converted to world units with
     * the current zoom, so a drag snaps the same distance at 10% and at 500%.
     * Snap targets are the four visible viewport edges plus every visible,
     * unselected element; the moving box is the union of the whole selection,
     * so grouped objects snap as one block. Panned canvases use the visible
     * world rectangle, never the fixed 0..width area.
     */
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!C) return;

    var SNAP_PX = 6;
    var GAP_PX = 2;

    function snapshotBox(snap, dx, dy) {
        var el = snap.el || {};
        var baseX = snap.bx !== undefined ? snap.bx : snap.x;
        var baseY = snap.by !== undefined ? snap.by : snap.y;
        return {
            x: baseX + dx,
            y: baseY + dy,
            w: snap.bw !== undefined ? snap.bw : (snap.w !== undefined ? snap.w : (el.width || 0)),
            h: snap.bh !== undefined ? snap.bh : (snap.h !== undefined ? snap.h : (el.height || 0))
        };
    }

    function movingBox(dx, dy) {
        var boxes = [];
        (C.dragSnapshot || []).forEach(function (snap) {
            if (!snap || !snap.el) return;
            if (C.isElementLocked && C.isElementLocked(snap.el)) return;
            boxes.push(snapshotBox(snap, dx, dy));
        });
        return C.unionBounds(boxes);
    }

    function closestLine(box, targets) {
        var edgesX = [box.x, box.x + box.w / 2, box.x + box.w];
        var edgesY = [box.y, box.y + box.h / 2, box.y + box.h];
        var bestX = null;
        var bestY = null;
        targets.forEach(function (target) {
            [target.x, target.x + target.w / 2, target.x + target.w].forEach(function (line) {
                edgesX.forEach(function (edge) {
                    var delta = line - edge;
                    if (bestX === null || Math.abs(delta) < Math.abs(bestX.delta)) {
                        bestX = { delta: delta, at: line, canvas: !!target.canvas };
                    }
                });
            });
            [target.y, target.y + target.h / 2, target.y + target.h].forEach(function (line) {
                edgesY.forEach(function (edge) {
                    var delta = line - edge;
                    if (bestY === null || Math.abs(delta) < Math.abs(bestY.delta)) {
                        bestY = { delta: delta, at: line, canvas: !!target.canvas };
                    }
                });
            });
        });
        return { x: bestX, y: bestY };
    }

    C.computeSnap = function computeSnap(dx, dy) {
        var box = movingBox(dx, dy);
        if (!box) {
            C.snapGuides = [];
            C.gapHints = [];
            return { dx: dx, dy: dy };
        }

        var view = C.visibleWorldRect();
        var targets = [{ x: view.x, y: view.y, w: view.w, h: view.h, canvas: true }];
        C.elements.forEach(function (item) {
            if (C.selectedElements && C.selectedElements.has(item)) return;
            if (item.x == null && item.x1 == null) return;
            if (C.isElementVisible && !C.isElementVisible(item)) return;
            targets.push(C.elementBox(item));
        });

        var threshold = C.screenPx(SNAP_PX);
        var best = closestLine(box, targets);
        var snapX = best.x && Math.abs(best.x.delta) <= threshold ? best.x.delta : 0;
        var snapY = best.y && Math.abs(best.y.delta) <= threshold ? best.y.delta : 0;

        C.snapGuides = [];
        if (best.x && Math.abs(best.x.delta) <= threshold) {
            C.snapGuides.push({ axis: "x", at: best.x.at, canvas: best.x.canvas });
        }
        if (best.y && Math.abs(best.y.delta) <= threshold) {
            C.snapGuides.push({ axis: "y", at: best.y.at, canvas: best.y.canvas });
        }

        var moved = { x: box.x + snapX, y: box.y + snapY, w: box.w, h: box.h };
        C.gapHints = gapHints(moved);
        return { dx: dx + snapX, dy: dy + snapY };
    };

    function gapHints(box) {
        var gaps = [];
        var row = C.elements.filter(function (item) {
            if (C.selectedElements && C.selectedElements.has(item)) return false;
            if (item.x == null && item.x1 == null) return false;
            if (C.isElementVisible && !C.isElementVisible(item)) return false;
            var itemBox = C.elementBox(item);
            return itemBox.y < box.y + box.h && itemBox.y + itemBox.h > box.y;
        }).sort(function (a, b) {
            return (C.elementBox(a).x) - (C.elementBox(b).x);
        });
        var left = null;
        var right = null;
        row.forEach(function (item) {
            var itemBox = C.elementBox(item);
            if (itemBox.x + itemBox.w <= box.x) {
                if (!left || itemBox.x + itemBox.w > left.x + left.w) left = itemBox;
            } else if (itemBox.x >= box.x + box.w) {
                if (!right || itemBox.x < right.x) right = itemBox;
            }
        });
        if (left && right) {
            var gapLeft = box.x - (left.x + left.w);
            var gapRight = right.x - (box.x + box.w);
            var tolerance = C.screenPx(GAP_PX);
            if (gapLeft >= 0 && gapRight >= 0 && Math.abs(gapLeft - gapRight) <= tolerance) {
                gaps.push({
                    x: left.x + left.w,
                    y: box.y + box.h / 2,
                    text: window.gbT ? window.gbT("canvas-equal-gaps", "equal gaps") : "equal gaps"
                });
            }
        }
        return gaps;
    }

    C.drawSnapGuides = function drawSnapGuides() {
        if (!C.ctx) return;
        var view = C.visibleWorldRect();
        C.ctx.save();
        C.ctx.strokeStyle = "var(--id-accent)";
        C.ctx.lineWidth = 1 / (C.zoom || 1);
        C.ctx.setLineDash([5 / (C.zoom || 1), 4 / (C.zoom || 1)]);
        (C.snapGuides || []).forEach(function (guide) {
            C.ctx.beginPath();
            if (guide.axis === "x") {
                C.ctx.moveTo(guide.at, view.y);
                C.ctx.lineTo(guide.at, view.y + view.h);
            } else {
                C.ctx.moveTo(view.x, guide.at);
                C.ctx.lineTo(view.x + view.w, guide.at);
            }
            C.ctx.stroke();
        });
        C.ctx.setLineDash([]);
        (C.gapHints || []).forEach(function (hint) {
            C.ctx.fillStyle = "var(--id-accent)";
            C.ctx.font = (11 / (C.zoom || 1)) + "px sans-serif";
            C.ctx.fillText(hint.text, hint.x, hint.y);
        });
        C.ctx.restore();
    };

    C.drawDragOrigins = function drawDragOrigins() {
        if (!C.ctx || !C.dragSnapshot || !C.dragSnapshot.length) return;
        var zoom = C.zoom || 1;
        var boxes = [];
        C.ctx.save();
        C.ctx.strokeStyle = "var(--id-muted)";
        C.ctx.lineWidth = 1 / zoom;
        C.ctx.setLineDash([4 / zoom, 4 / zoom]);
        C.dragSnapshot.forEach(function (snap) {
            var el = snap.el;
            if (!el || el.x == null) return;
            if (C.isElementLocked && C.isElementLocked(el)) return;
            var box = snapshotBox(snap, 0, 0);
            boxes.push(box);
            C.ctx.strokeRect(box.x, box.y, box.w || 40, box.h || 30);
        });
        if (boxes.length > 1) {
            var group = C.unionBounds(boxes);
            C.ctx.strokeStyle = "var(--id-accent)";
            C.ctx.setLineDash([]);
            C.ctx.strokeRect(group.x, group.y, group.w, group.h);
        }
        C.ctx.restore();
    };
})();
