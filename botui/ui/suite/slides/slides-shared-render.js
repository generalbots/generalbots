"use strict";
/* Safe read-only rich renderer for shared Slides decks (text, tables, charts,
 * images, media and optional public notes). Never injects deck HTML. */
(function (window) {
    var SVG_NS = "http://www.w3.org/2000/svg";
    var DEFAULT_W = 960;
    var DEFAULT_H = 540;

    function tr(key, fallback, params) {
        var value = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (value == null || value === key) value = fallback || key;
        if (params && typeof value === "string") {
            Object.keys(params).forEach(function (name) {
                value = String(value).split("{" + name + "}").join(String(params[name]))
                    .split("{ $" + name + " }").join(String(params[name]));
            });
        }
        return value;
    }

    function safeSrc(value, kind) {
        var src = String(value == null ? "" : value).trim();
        if (!src || src.length > 8 * 1024 * 1024) return "";
        if (src.charAt(0) === "/" && src.charAt(1) !== "/") return src;
        if (/^https?:\/\/[^\s]+$/i.test(src)) return src;
        var dataKind = kind === "image" ? "image" : (kind === "video" ? "video" : "audio");
        return new RegExp("^data:" + dataKind + "\\/[a-z0-9.+-]+(;[a-z0-9=_-]+)*,", "i").test(src)
            ? src : "";
    }

    function safeCssColor(value) {
        var color = String(value == null ? "" : value).trim();
        if (!color) return "";
        if (/^var\(--[a-z0-9-]+\)$/i.test(color)) return color;
        if (/^#[0-9a-f]{3,8}$/i.test(color)) return color;
        if (/^(?:rgb|rgba|hsl|hsla)\([0-9.,%\s/+-]+\)$/i.test(color)) return color;
        if (/^[a-z]+$/i.test(color)) return color;
        return "";
    }

    var FONT_FALLBACKS = {
        arial: 'Arial, "Liberation Sans", "Helvetica Neue", Helvetica, sans-serif',
        helvetica: 'Helvetica, Arial, "Liberation Sans", sans-serif',
        calibri: 'Calibri, Carlito, "Segoe UI", Arial, "Liberation Sans", sans-serif',
        cambria: 'Cambria, Caladea, Georgia, "Liberation Serif", serif',
        "times new roman": '"Times New Roman", "Liberation Serif", Times, serif',
        "courier new": '"Courier New", "Liberation Mono", Courier, monospace',
        consolas: 'Consolas, "Liberation Mono", Menlo, monospace'
    };

    function fontStack(value) {
        var raw = String(value == null ? "" : value).trim();
        if (!raw) return "";
        var first = raw.split(",")[0].trim().replace(/^["']|["']$/g, "").toLowerCase();
        return FONT_FALLBACKS[first] || raw;
    }

    function appendTokenizedText(node, textValue) {
        var text = String(textValue == null ? "" : textValue);
        if (!/[0-9]/.test(text)) {
            node.textContent = text;
            return;
        }
        var lines = text.split("\n");
        lines.forEach(function (line, lineIndex) {
            if (lineIndex > 0) node.appendChild(document.createTextNode("\n"));
            var parts = line.match(/\s+|\S+/g) || [];
            parts.forEach(function (part) {
                if (/^\s+$/.test(part) || !/[0-9]/.test(part)) {
                    node.appendChild(document.createTextNode(part));
                } else {
                    var token = elementNode("span", "slides-shared-nowrap", part);
                    token.style.whiteSpace = "nowrap";
                    node.appendChild(token);
                }
            });
        });
    }

    function plainText(element) {
        var content = (element && element.content) || {};
        if (typeof content.text === "string" && content.text.trim()) return content.text;
        if (Array.isArray(content.paragraphs) && content.paragraphs.length) {
            return content.paragraphs.map(function (paragraph) {
                return (paragraph && Array.isArray(paragraph.runs) ? paragraph.runs : [])
                    .map(function (run) { return run && typeof run.text === "string" ? run.text : ""; })
                    .join("");
            }).filter(function (line) { return line.trim(); }).join("\n");
        }
        if (typeof content.html === "string" && content.html.trim()) {
            return content.html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
        }
        return "";
    }

    function elementNode(tag, className, textValue) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (textValue !== undefined && textValue !== null) node.textContent = String(textValue);
        return node;
    }

    function numberOr(value, fallback) {
        var number = Number(value);
        return isFinite(number) ? number : fallback;
    }

    function positionElement(node, element, dims) {
        node.style.left = (numberOr(element.x, 0) / dims.w * 100).toFixed(3) + "%";
        node.style.top = (numberOr(element.y, 0) / dims.h * 100).toFixed(3) + "%";
        node.style.width = (Math.max(1, numberOr(element.width, 120)) / dims.w * 100).toFixed(3) + "%";
        node.style.height = (Math.max(1, numberOr(element.height, 60)) / dims.h * 100).toFixed(3) + "%";
        var rotation = numberOr(Number(element.rotation), 0);
        if (rotation) node.style.transform = "rotate(" + rotation + "deg)";
        var z = Number(element.z_index);
        if (isFinite(z)) node.style.zIndex = String(Math.round(z));
        return node;
    }

    function applyTextStyle(node, element, dims) {
        var style = (element && element.style) || {};
        var size = numberOr(style.font_size, 18);
        if (size <= 0) size = 18;
        node.style.fontSize = (size / dims.w * 100).toFixed(3) + "cqw";
        var color = safeCssColor(style.color);
        if (color) node.style.color = color;
        var family = fontStack(style.font_family);
        if (family) node.style.fontFamily = family;
        if (style.font_weight) node.style.fontWeight = String(style.font_weight);
        if (style.font_style) node.style.fontStyle = String(style.font_style);
        if (style.text_align && /^(left|right|center|justify)$/i.test(String(style.text_align))) {
            node.style.textAlign = String(style.text_align);
        }
        if (numberOr(style.line_height, 0) > 0) node.style.lineHeight = String(style.line_height);
        if (style.rtl === true) node.dir = "rtl";
        if (style.bullet) node.classList.add("slides-shared-bullets");
    }

    function renderTable(element, dims) {
        var data = element && element.content && element.content.table_data;
        if (!data || !Array.isArray(data.cells)) return null;
        var table = elementNode("table", "slides-shared-element slides-shared-table");
        table.setAttribute("data-shared-table", "1");
        var rows = Math.max(1, Math.min(Number(data.rows) || data.cells.length, 200));
        var cols = Math.max(1, Math.min(Number(data.cols) || 1, 60));
        var tbody = document.createElement("tbody");
        for (var r = 0; r < rows; r += 1) {
            var trNode = document.createElement("tr");
            var cells = Array.isArray(data.cells[r]) ? data.cells[r] : [];
            for (var c = 0; c < cols; c += 1) {
                var cell = cells[c] || {};
                var cellText = typeof cell === "string" ? cell : String(cell.content || "");
                var cellTag = r === 0 && rows > 1 ? "th" : "td";
                var node = elementNode(cellTag, "", cellText);
                var cellStyle = cell && typeof cell === "object" ? cell.style : null;
                if (cellStyle && typeof cellStyle === "object") {
                    var fill = safeCssColor(cellStyle.fill);
                    if (fill) node.style.background = fill;
                    var ink = safeCssColor(cellStyle.color);
                    if (ink) node.style.color = ink;
                    var stroke = safeCssColor(cellStyle.stroke);
                    if (stroke) node.style.borderColor = stroke;
                    var cellFamily = fontStack(cellStyle.font_family);
                    if (cellFamily) node.style.fontFamily = cellFamily;
                    if (cellStyle.font_weight) node.style.fontWeight = String(cellStyle.font_weight);
                    if (cellStyle.text_align && /^(left|right|center|justify)$/i.test(String(cellStyle.text_align))) {
                        node.style.textAlign = String(cellStyle.text_align);
                    }
                }
                var colspan = Number(cell.colspan);
                if (isFinite(colspan) && colspan > 1) node.setAttribute("colspan", String(Math.min(colspan, cols)));
                var rowspan = Number(cell.rowspan);
                if (isFinite(rowspan) && rowspan > 1) node.setAttribute("rowspan", String(Math.min(rowspan, rows)));
                trNode.appendChild(node);
            }
            tbody.appendChild(trNode);
        }
        table.appendChild(tbody);
        applyTextStyle(table, element, dims);
        return positionElement(table, element, dims);
    }

    function svgNode(tag, attrs) {
        var node = document.createElementNS(SVG_NS, tag);
        Object.keys(attrs || {}).forEach(function (name) { node.setAttribute(name, String(attrs[name])); });
        return node;
    }

    function renderChart(element, dims) {
        var data = element && element.content && element.content.chart_data;
        if (!data) return null;
        var labels = (Array.isArray(data.labels) ? data.labels : []).slice(0, 80);
        var datasets = (Array.isArray(data.datasets) ? data.datasets : [])
            .filter(function (dataset) { return dataset && typeof dataset === "object"; })
            .slice(0, 12);
        var svg = svgNode("svg", {
            viewBox: "0 0 320 200",
            preserveAspectRatio: "xMidYMid meet",
            role: "img",
            "aria-label": tr("slides-shared-chart", "Chart")
        });
        svg.classList.add("slides-shared-element", "slides-shared-chart");
        svg.setAttribute("data-chart-type", String(data.chart_type || "bar"));
        var title = element && element.content && typeof element.content.text === "string"
            ? element.content.text.trim() : "";
        if (title) {
            var titleNode = svgNode("text", {
                x: 160, y: 12, "text-anchor": "middle", "font-size": "11",
                "font-weight": "600", "class": "slides-shared-chart-title",
                style: "fill: var(--id-ink)"
            });
            titleNode.textContent = title;
            svg.appendChild(titleNode);
        }
        var maxValue = 0;
        datasets.forEach(function (dataset) {
            (Array.isArray(dataset.data) ? dataset.data.slice(0, 80) : []).forEach(function (value) {
                var n = Number(value);
                if (isFinite(n) && Math.abs(n) > maxValue) maxValue = Math.abs(n);
            });
        });
        if (!maxValue) maxValue = 1;
        var chartType = String(data.chart_type || "column").toLowerCase();
        if (chartType === "pie" || chartType === "doughnut" || chartType === "donut") {
            var values = datasets.length && Array.isArray(datasets[0].data)
                ? datasets[0].data.slice(0, 80) : [];
            var total = values.reduce(function (sum, value) {
                var n = Number(value);
                return sum + (isFinite(n) && n > 0 ? n : 0);
            }, 0) || 1;
            var colors = ["var(--id-accent)", "var(--id-accent-text)", "var(--id-muted)", "var(--id-line)", "var(--id-accent-soft)"];
            var start = -Math.PI / 2, cx = 160, cy = 100, radius = 82;
            values.forEach(function (value, index) {
                var n = Number(value);
                if (!isFinite(n) || n <= 0) return;
                var end = start + (n / total) * Math.PI * 2;
                var x1 = cx + radius * Math.cos(start), y1 = cy + radius * Math.sin(start);
                var x2 = cx + radius * Math.cos(end), y2 = cy + radius * Math.sin(end);
                var large = end - start > Math.PI ? 1 : 0;
                var fill = safeCssColor(datasets[0].color && index === 0 ? datasets[0].color : "") ||
                    colors[index % colors.length];
                var path = svgNode("path", {
                    d: "M " + cx + " " + cy + " L " + x1.toFixed(2) + " " + y1.toFixed(2) +
                        " A " + radius + " " + radius + " 0 " + large + " 1 " +
                        x2.toFixed(2) + " " + y2.toFixed(2) + " Z"
                });
                path.style.fill = fill;
                svg.appendChild(path);
                start = end;
            });
            if (chartType === "doughnut" || chartType === "donut") {
                svg.appendChild(svgNode("circle", { cx: cx, cy: cy, r: 42, style: "fill: var(--id-surface-solid)" }));
            }
            return positionElement(svg, element, dims);
        }
        var left = 34, plotTop = 22, plotWidth = 272, plotHeight = 126;
        var bottom = plotTop + plotHeight;
        var categoryCount = Math.max(1, labels.length || (datasets[0] && datasets[0].data ? datasets[0].data.length : 0));
        var groupWidth = plotWidth / categoryCount;
        var ticks = [];
        for (var tickIndex = 0; tickIndex <= 4; tickIndex += 1) {
            var tickValue = maxValue * (4 - tickIndex) / 4;
            var tickLabel = Math.abs(tickValue - Math.round(tickValue)) < 0.001
                ? String(Math.round(tickValue))
                : String(Math.round(tickValue * 100) / 100);
            ticks.push({ value: tickValue, label: tickLabel });
            var gridY = plotTop + (plotHeight / 4) * tickIndex;
            svg.appendChild(svgNode("line", {
                x1: left, y1: gridY.toFixed(2), x2: left + plotWidth, y2: gridY.toFixed(2),
                stroke: "var(--id-line)", "stroke-width": "0.5", "class": "slides-shared-chart-gridline"
            }));
            var yTick = svgNode("text", {
                x: left - 4, y: (gridY + 3).toFixed(2), "text-anchor": "end", "font-size": "8",
                "class": "slides-shared-chart-y-tick", style: "fill: var(--id-muted)"
            });
            yTick.textContent = tickLabel;
            svg.appendChild(yTick);
        }
        svg.appendChild(svgNode("line", {
            x1: left, y1: plotTop, x2: left, y2: bottom,
            stroke: "var(--id-muted)", "stroke-width": "0.75", "class": "slides-shared-chart-axis"
        }));
        svg.appendChild(svgNode("line", {
            x1: left, y1: bottom, x2: left + plotWidth, y2: bottom,
            stroke: "var(--id-muted)", "stroke-width": "0.75", "class": "slides-shared-chart-axis"
        }));
        labels.forEach(function (label, index) {
            var textNode = svgNode("text", {
                x: (left + groupWidth * (index + 0.5)).toFixed(2), y: bottom + 14,
                "text-anchor": "middle", "font-size": "9", "class": "slides-shared-chart-x-label",
                style: "fill: var(--id-muted)"
            });
            textNode.textContent = String(label == null ? "" : label);
            svg.appendChild(textNode);
        });
        datasets.forEach(function (dataset, datasetIndex) {
            var values = Array.isArray(dataset.data) ? dataset.data.slice(0, 80) : [];
            var color = safeCssColor(dataset.color) || "var(--id-accent)";
            if (chartType === "line" || chartType === "area") {
                var points = [];
                values.forEach(function (value, index) {
                    var n = Number(value);
                    if (!isFinite(n)) return;
                    var px = left + groupWidth * (index + 0.5);
                    var py = bottom - (Math.abs(n) / maxValue) * plotHeight;
                    points.push(px.toFixed(2) + "," + py.toFixed(2));
                });
                if (points.length) {
                    if (chartType === "area") {
                        var area = svgNode("polygon", {
                            points: points[0].split(",")[0] + "," + bottom + " " + points.join(" ") +
                                " " + points[points.length - 1].split(",")[0] + "," + bottom
                        });
                        area.style.fill = color;
                        area.style.opacity = "0.22";
                        svg.appendChild(area);
                    }
                    var line = svgNode("polyline", { points: points.join(" "), fill: "none", "stroke-width": "2" });
                    line.style.stroke = color;
                    svg.appendChild(line);
                }
            } else {
                var perCategory = datasets.length || 1;
                var barWidth = Math.max(2, (groupWidth * 0.7) / perCategory);
                values.forEach(function (value, index) {
                    var n = Number(value);
                    if (!isFinite(n)) return;
                    var height = Math.max(0, (Math.abs(n) / maxValue) * plotHeight);
                    var x = left + groupWidth * index + groupWidth * 0.15 + datasetIndex * barWidth;
                    var rect = svgNode("rect", {
                        x: x.toFixed(2), y: (bottom - height).toFixed(2),
                        width: barWidth.toFixed(2), height: height.toFixed(2)
                    });
                    rect.style.fill = color;
                    svg.appendChild(rect);
                });
            }
        });
        if (datasets.length) {
            var legend = svgNode("g", { "class": "slides-shared-chart-legend" });
            datasets.forEach(function (dataset, datasetIndex) {
                var color = safeCssColor(dataset.color) || "var(--id-accent)";
                var lx = left + (datasetIndex % 3) * 92;
                var ly = 180 + Math.floor(datasetIndex / 3) * 12;
                var swatch = svgNode("rect", {
                    x: lx, y: (ly - 7).toFixed(2), width: "7", height: "7", style: "fill: " + color
                });
                legend.appendChild(swatch);
                var labelNode = svgNode("text", {
                    x: lx + 10, y: ly.toFixed(2), "font-size": "8",
                    "class": "slides-shared-chart-legend-label", style: "fill: var(--id-text)"
                });
                labelNode.textContent = String(dataset.label || ("Series " + (datasetIndex + 1)));
                legend.appendChild(labelNode);
            });
            svg.appendChild(legend);
        }
        return positionElement(svg, element, dims);
    }

    function renderElement(element, dims) {
        if (!element || typeof element !== "object") return null;
        var kind = String(element.element_type || "text").toLowerCase();
        if (kind === "table") {
            return renderTable(element, dims) ||
                positionElement(elementNode("div", "slides-shared-element slides-shared-empty",
                    tr("slides-shared-table", "Table")), element, dims);
        }
        if (kind === "chart") {
            return renderChart(element, dims) ||
                positionElement(elementNode("div", "slides-shared-element slides-shared-empty",
                    tr("slides-shared-chart", "Chart")), element, dims);
        }
        if (kind === "image") {
            var content = element.content || {};
            var src = safeSrc(content.src, "image");
            var wrapper = elementNode("div", "slides-shared-element slides-shared-image-element");
            positionElement(wrapper, element, dims);
            if (src) {
                var img = document.createElement("img");
                img.className = "slides-shared-image";
                img.src = src;
                img.alt = String(content.alt || content.text || tr("slides-shared-image", "Image"));
                img.loading = "lazy";
                img.decoding = "async";
                img.referrerPolicy = "no-referrer";
                wrapper.appendChild(img);
            } else {
                wrapper.appendChild(elementNode("span", "slides-shared-missing-media",
                    String(content.alt || content.text || tr("slides-shared-image", "Image"))));
            }
            return wrapper;
        }
        if (kind === "video" || kind === "audio") {
            var mediaContent = element.content || {};
            var mediaSrc = safeSrc(mediaContent.src, kind);
            if (!mediaSrc) return null;
            var mediaNode = document.createElement(kind);
            mediaNode.className = "slides-shared-element slides-shared-media";
            mediaNode.controls = true;
            mediaNode.preload = "metadata";
            mediaNode.src = mediaSrc;
            return positionElement(mediaNode, element, dims);
        }
        var textValue = plainText(element);
        if (!textValue && kind !== "shape") return null;
        var node = elementNode("div", "slides-shared-element slides-shared-text slides-shared-" + kind);
        appendTokenizedText(node, textValue);
        if (kind === "shape") {
            var style = element.style || {};
            var fill = safeCssColor(style.fill);
            if (fill) node.style.background = fill;
            var textColor = safeCssColor(style.color);
            if (textColor) node.style.color = textColor;
        }
        applyTextStyle(node, element, dims);
        return positionElement(node, element, dims);
    }

    function renderMediaItem(item, dims) {
        if (!item || typeof item !== "object") return null;
        var kind = String(item.media_type || "").toLowerCase();
        if (kind === "image") {
            return renderElement({
                id: item.id, element_type: "image", x: item.x, y: item.y,
                width: item.width, height: item.height,
                content: { src: item.src, alt: item.alt || item.caption || "" },
                style: {}, z_index: 1
            }, dims);
        }
        if (kind !== "video" && kind !== "audio") return null;
        var src = safeSrc(item.src, kind);
        if (!src) return null;
        var node = document.createElement(kind);
        node.className = "slides-shared-element slides-shared-media";
        node.controls = true;
        node.preload = "metadata";
        node.src = src;
        var poster = safeSrc(item.poster, "image");
        if (kind === "video" && poster) node.poster = poster;
        return positionElement(node, item, dims);
    }

    function dimsOf(deck) {
        var size = deck && deck.slide_size;
        var width = Number(size && size.width), height = Number(size && size.height);
        return {
            w: isFinite(width) && width > 0 ? width : DEFAULT_W,
            h: isFinite(height) && height > 0 ? height : DEFAULT_H
        };
    }

    function renderSlide(slide, index, dims, enterSlide) {
        var section = document.createElement("section");
        section.className = "slides-shared-slide";
        var head = elementNode("div", "slides-shared-slide-head");
        head.appendChild(elementNode("span", "slides-shared-number", String(index + 1)));
        section.appendChild(head);
        var canvas = elementNode("div", "slides-shared-canvas");
        canvas.style.aspectRatio = dims.w + " / " + dims.h;
        canvas.setAttribute("data-shared-canvas", "1");
        var background = (slide && slide.background) || {};
        var bgColor = safeCssColor(background.color);
        if (bgColor) canvas.style.backgroundColor = bgColor;
        var bgImage = safeSrc(background.image_url, "image");
        if (bgImage) canvas.style.backgroundImage = 'url("' + bgImage.replace(/["\\\n\r]/g, "") + '")';
        var elements = (slide && Array.isArray(slide.elements)) ? slide.elements.slice() : [];
        elements.sort(function (a, b) {
            var az = Number(a && a.z_index), bz = Number(b && b.z_index);
            if (isFinite(az) && isFinite(bz) && az !== bz) return az - bz;
            return ((Number(a && a.y) || 0) - (Number(b && b.y) || 0)) ||
                ((Number(a && a.x) || 0) - (Number(b && b.x) || 0));
        });
        var rendered = 0;
        elements.forEach(function (element) {
            var node = renderElement(element, dims);
            if (node) { canvas.appendChild(node); rendered += 1; }
        });
        ((slide && Array.isArray(slide.media)) ? slide.media : []).forEach(function (item) {
            var node = renderMediaItem(item, dims);
            if (node) { canvas.appendChild(node); rendered += 1; }
        });
        if (!rendered) canvas.appendChild(elementNode("p", "slides-shared-empty", "—"));
        section.appendChild(canvas);
        var notes = slide && typeof slide.notes === "string" ? slide.notes.trim() : "";
        if (notes) {
            var notesBox = elementNode("aside", "slides-shared-notes");
            notesBox.appendChild(elementNode("span", "slides-shared-notes-label",
                tr("slides-shared-notes", "Speaker notes")));
            notesBox.appendChild(elementNode("p", "slides-shared-notes-text", notes));
            section.appendChild(notesBox);
        }
        section.setAttribute("data-slide-index", String(index));
        if (slide && slide.id) section.setAttribute("data-slide-id", String(slide.id));
        section.addEventListener("click", function () {
            if (typeof enterSlide === "function") enterSlide(index, slide && slide.id ? slide.id : "");
        });
        return section;
    }

    function renderDeck(host, deck, enterSlide) {
        if (!host) return;
        host.innerHTML = "";
        var dims = dimsOf(deck);
        ((deck && Array.isArray(deck.slides)) ? deck.slides : []).forEach(function (slide, index) {
            host.appendChild(renderSlide(slide, index, dims, enterSlide));
        });
    }

    window.GBSlidesSharedRender = {
        renderDeck: renderDeck,
        renderSlide: renderSlide,
        safeSrc: safeSrc,
        safeCssColor: safeCssColor,
        fontStack: fontStack,
        dimsOf: dimsOf
    };
})(window);
