"use strict";

/* #3484 — restricted vector sanitiser and JPEG rasteriser for signatures.
 *
 * The browser rasterises the sanitised vector so the delivered image is a
 * bounded JPEG. Nothing in the source may script, load a resource or exceed the
 * geometry bound; the same rules are enforced again by the server. */

(function () {
    var MAX_SOURCE_CHARS = 20000;
    var MAX_DIMENSION = 4096;
    var MAX_JPEG_DIMENSION = 1600;
    var ALLOWED = ["svg", "g", "rect", "circle", "ellipse", "line", "polyline", "polygon", "path", "text", "tspan", "title", "desc", "defs", "lineargradient", "radialgradient", "stop"];
    var FORBIDDEN = ["<script", "<foreignobject", "<iframe", "<embed", "<object", "<style", "<link", "<meta", "<image", "<use", "javascript:", "vbscript:", "url(", "@import", "data:text/html"];

    /** Pure: rejects active content, external loads and excessive geometry. */
    function sanitize(source) {
        var text = String(source == null ? "" : source);
        if (!text.trim()) throw new Error("signature-source-empty");
        if (text.length > MAX_SOURCE_CHARS) throw new Error("signature-source-too-large");
        var lower = text.toLowerCase();
        FORBIDDEN.forEach(function (token) {
            if (lower.indexOf(token) >= 0) throw new Error("signature-source-active-content");
        });
        if (/(^|[\s"'<])on[a-z]+\s*=/.test(lower)) throw new Error("signature-source-active-content");
        var cleaned = text;
        ["script", "foreignobject", "iframe", "object", "embed", "style", "image"].forEach(function (tag) {
            var open = "<" + tag;
            var close = "</" + tag;
            while (true) {
                var current = cleaned.toLowerCase();
                var start = current.indexOf(open);
                if (start < 0) break;
                var end = current.indexOf(close, start);
                if (end < 0) { cleaned = cleaned.slice(0, start); break; }
                var closeEnd = cleaned.indexOf(">", end);
                cleaned = cleaned.slice(0, start) + cleaned.slice(closeEnd + 1);
            }
        });
        var tags = cleaned.match(/<\s*\/?\s*([a-z][\w:-]*)/gi) || [];
        tags.forEach(function (match) {
            var name = match.replace(/[<\s/]/g, "").split(":")[0].toLowerCase();
            if (ALLOWED.indexOf(name) < 0) throw new Error("signature-source-active-content");
        });
        var geometry = /viewbox\s*=\s*"([^"]+)"/i.exec(cleaned);
        if (geometry) {
            var numbers = geometry[1].split(/[\s,]+/).map(function (part) { return parseInt(part, 10); });
            if (numbers.length === 4 && (numbers[2] > MAX_DIMENSION || numbers[3] > MAX_DIMENSION)) {
                throw new Error("signature-source-dimensions");
            }
        }
        var width = /(?:^|[\s"'])width\s*=\s*"(\d+)"/i.exec(cleaned);
        var height = /(?:^|[\s"'])height\s*=\s*"(\d+)"/i.exec(cleaned);
        if ((width && parseInt(width[1], 10) > MAX_DIMENSION)
            || (height && parseInt(height[1], 10) > MAX_DIMENSION)) {
            throw new Error("signature-source-dimensions");
        }
        var href = /(?:href|src)\s*=\s*"([^"]*)"/gi;
        var match;
        while ((match = href.exec(cleaned)) !== null) {
            var url = match[1].trim().toLowerCase();
            if (url && url.indexOf("#") !== 0 && !/^(https?:|mailto:|tel:)/.test(url)) {
                throw new Error("signature-source-external-resource");
            }
        }
        return cleaned;
    }

    function dataUrl(markup) {
        return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(markup);
    }

    function loadImage(url) {
        return new Promise(function (resolve, reject) {
            var image = new Image();
            image.onload = function () { resolve(image); };
            image.onerror = function () { reject(new Error("signature-image-invalid")); };
            image.src = url;
        });
    }

    function wrapLines(context, text, maxWidth) {
        var words = String(text || "").split(/\s+/).filter(Boolean);
        var lines = [];
        var current = "";
        words.forEach(function (word) {
            var candidate = current ? current + " " + word : word;
            if (context.measureText(candidate).width > maxWidth && current) {
                lines.push(current);
                current = word;
            } else {
                current = candidate;
            }
        });
        if (current) lines.push(current);
        return lines.length ? lines : [""];
    }

    /** Rasterises the design to a bounded JPEG with an explicit background. */
    function renderJpeg(design, svgMarkup) {
        var width = 1600;
        var margin = 72;
        // Room for a wrapped name, contact lines and up to eight links. The
        // result stays inside MAX_JPEG_DIMENSION, so the server accepts it.
        var height = design.layout === "inline" ? 760 : 980;
        var canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = height;
        var context = canvas.getContext("2d");
        if (!context) return Promise.reject(new Error("signature-image-encode-failed"));
        context.fillStyle = design.background || "#ffffff";
        context.fillRect(0, 0, width, height);
        var textLeft = margin;
        var textWidth = width - margin * 2;
        var logoImage = svgMarkup ? loadImage(dataUrl(svgMarkup)) : Promise.resolve(null);
        return logoImage.then(function (image) {
            if (image) {
                var maxLogo = design.layout === "inline" ? 420 : 520;
                var logoMaxHeight = design.layout === "inline" ? 340 : 220;
                var scale = Math.min(maxLogo / image.width, logoMaxHeight / image.height, 1);
                var logoWidth = Math.round(image.width * scale);
                var logoHeight = Math.round(image.height * scale);
                context.drawImage(image, margin, margin, logoWidth, logoHeight);
                if (design.layout === "inline") {
                    textLeft = margin + logoWidth + 48;
                    textWidth = width - textLeft - margin;
                }
            }
            var cursor = design.layout === "inline" ? margin + 40 : (image ? margin + 260 : margin + 40);
            context.textBaseline = "top";
            context.fillStyle = design.accent || "#1f2937";
            context.font = "700 56px system-ui, sans-serif";
            wrapLines(context, design.name || "", textWidth).forEach(function (line) {
                context.fillText(line, textLeft, cursor);
                cursor += 66;
            });
            context.fillStyle = "#111827";
            context.font = "400 34px system-ui, sans-serif";
            [design.role, design.email, design.phone].forEach(function (line) {
                wrapLines(context, line || "", textWidth).forEach(function (part) {
                    if (!part) return;
                    context.fillText(part, textLeft, cursor);
                    cursor += 44;
                });
            });
            context.fillStyle = design.accent || "#1f2937";
            context.font = "400 30px system-ui, sans-serif";
            design.links.forEach(function (link) {
                var label = link.label || link.href;
                wrapLines(context, label + "  " + link.href, textWidth).forEach(function (part) {
                    context.fillText(part, textLeft, cursor);
                    cursor += 38;
                });
            });
            if (height > MAX_JPEG_DIMENSION || width > MAX_JPEG_DIMENSION) {
                throw new Error("signature-image-dimensions");
            }
            return canvas.toDataURL("image/jpeg", 0.9);
        });
    }

    window.GBSignatureVector = {
        sanitize: sanitize,
        dataUrl: dataUrl,
        renderJpeg: renderJpeg
    };
})();
