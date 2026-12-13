"use strict";

/* #3484 — desktop, narrow and plain-text previews for the signature designer. */

(function () {
    function escapeText(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function card(design, logoDataUrl) {
        var accent = design.accent || "#1f2937";
        var parts = [];
        if (logoDataUrl) {
            parts.push('<img class="signature-preview-logo" alt="' + escapeText(design.logo_alt) +
                '" src="' + escapeText(logoDataUrl) + '" />');
        }
        parts.push('<div class="signature-preview-lines">');
        if (design.name) {
            parts.push('<strong style="color:' + escapeText(accent) + '">' + escapeText(design.name) + "</strong>");
        }
        [design.role, design.email, design.phone].forEach(function (line) {
            if (line) parts.push("<div>" + escapeText(line) + "</div>");
        });
        if (design.links && design.links.length) {
            parts.push("<div>" + design.links.map(function (link) {
                return '<a href="' + escapeText(link.href) + '" style="color:' + escapeText(accent) + '">' +
                    escapeText(link.label || link.href) + "</a>";
            }).join(" · ") + "</div>");
        }
        parts.push("</div>");
        return '<div class="signature-preview-card ' +
            (design.layout === "inline" ? "is-inline" : "is-stacked") +
            '" style="background:' + escapeText(design.background) +
            ';border-color:' + escapeText(accent) + '">' + parts.join("") + "</div>";
    }

    function plain(design) {
        var lines = [design.name, design.role, design.email, design.phone].filter(Boolean);
        (design.links || []).forEach(function (link) {
            lines.push(link.label ? link.label + " <" + link.href + ">" : link.href);
        });
        return '<pre class="signature-preview-plain">' + escapeText(lines.join("\n")) + "</pre>";
    }

    window.GBSignaturePreview = { card: card, plain: plain };
})();
