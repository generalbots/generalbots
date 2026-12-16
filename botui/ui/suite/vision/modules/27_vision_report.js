/* #4062 — reviewable inspection report and local export.
 *
 * The renderer only describes what a person recorded. Missing analysis is
 * stated as missing; the copy never claims the delivery is undamaged, and the
 * report never infers responsibility, repair cost or a final decision.
 */
(function (global) {
  "use strict";

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function percent(value) {
    var number = Number(value);
    if (!Number.isFinite(number)) return "0%";
    return (Math.round(Math.min(1, Math.max(0, number)) * 1000) / 10) + "%";
  }

  function viewsOf(report) {
    return Array.isArray(report && report.views) ? report.views : [];
  }

  function textOf(report) {
    var summary = report && report.summary ? report.summary : {};
    return summary.complete
      ? t("vision-inspect-report-complete", "Every view has been reviewed.")
      : t("vision-inspect-report-incomplete", "Some views still need review.");
  }

  function analysisNote(report) {
    var analysis = report && report.analysis ? report.analysis : {};
    if (analysis.available !== true) {
      return t("vision-inspect-analysis-none",
        "No automatic analysis was used. Pending observations are not confirmed.");
    }
    return t("vision-inspect-analysis-suggestions",
      "Automatic suggestions are proposals. Only confirmed observations count.");
  }

  function originLabel(origin) {
    return origin === "suggestion"
      ? t("vision-inspect-origin-suggestion", "Proposed automatically")
      : t("vision-inspect-origin-human", "Marked by a person");
  }

  function annotationLayer(view) {
    var marks = Array.isArray(view.marks) ? view.marks : [];
    if (!marks.length) return "";
    return '<div class="vision-inspection-annotations" aria-hidden="true">' +
      marks.map(function (mark) {
        var rect = mark.rect || {};
        return '<span class="vision-inspection-callout" style="left:' + percent(rect.x) +
          ";top:" + percent(rect.y) + ";width:" + percent(rect.width) +
          ";height:" + percent(rect.height) + '">' +
          '<span class="vision-inspection-callout-number">' + esc(mark.number) + "</span></span>";
      }).join("") + "</div>";
  }

  function calloutList(view, idPrefix) {
    var marks = Array.isArray(view.marks) ? view.marks : [];
    if (!marks.length) return "";
    return '<ol class="vision-inspection-callouts" id="' + esc(idPrefix) + '-callouts">' +
      marks.map(function (mark) {
        var rect = mark.rect || {};
        return '<li value="' + esc(mark.number) + '"><strong>' +
          esc(t("vision-inspect-callout", "Mark {number}: {text}", {
            number: mark.number,
            text: mark.label || t("vision-inspect-observation", "Observation")
          })) + "</strong>" +
          ' <span class="vision-inspection-origin">' + esc(originLabel(mark.origin)) + "</span>" +
          ' <span class="vision-inspection-region">' + percent(rect.x) + " / " +
          percent(rect.y) + " · " + percent(rect.width) + " × " + percent(rect.height) +
          "</span></li>";
      }).join("") + "</ol>";
  }

  function renderFigure(view, idPrefix, annotated) {
    var marks = Array.isArray(view.marks) ? view.marks : [];
    var trust = "vision-inspection-annotated";
    return '<figure class="vision-inspection-figure' + (annotated ? " " + trust : "") + '">' +
      '<figcaption><strong>' + esc(view.role_label || "") + "</strong> · " + esc(view.name || "") +
      ' <span class="vision-inspection-figure-kind">' +
      esc(annotated ? t("vision-inspect-annotated", "Annotated") :
        t("vision-inspect-original", "Original")) + "</span></figcaption>" +
      '<div class="vision-inspection-stage">' +
      '<img src="' + esc(view.original) + '" alt="' + esc((view.role_label || "") + " · " + (view.name || "")) + '">' +
      (annotated ? annotationLayer(view) : "") + "</div>" +
      (annotated ? calloutList(view, idPrefix) : "") + "</figure>";
  }

  function renderView(view, index) {
    var idPrefix = "vision-view-" + index;
    var html = '<section class="vision-inspection-view" data-source-id="' + esc(view.id) + '">' +
      '<h4 class="vision-inspection-view-title">' + esc(view.role_label || "") + " · " +
      esc(view.name || "") + "</h4>" +
      renderFigure(view, idPrefix, false);
    if (Array.isArray(view.marks) && view.marks.length) {
      html += renderFigure(view, idPrefix, true);
    }
    html += '<p class="vision-inspection-view-state">' + esc(view.review === "reviewed"
      ? t("vision-inspect-status-confirmed", "Confirmed")
      : t("vision-inspect-status-pending", "Needs review")) + "</p></section>";
    return html;
  }

  function renderEntries(entries, heading, kind) {
    var list = Array.isArray(entries) ? entries : [];
    if (!list.length) {
      return '<section class="vision-inspection-review-section"><h4>' + esc(heading) +
        ' <span class="vision-inspection-count">0</span></h4><p class="vision-inspection-empty">' +
        esc(t("vision-inspect-no-observations", "No observations recorded.")) + "</p></section>";
    }
    return '<section class="vision-inspection-review-section vision-inspection-' + kind + '">' +
      "<h4>" + esc(heading) + ' <span class="vision-inspection-count">' + list.length +
      "</span></h4><ul>" + list.map(function (entry) {
        var where = [entry.view, entry.view_name].filter(Boolean).join(" · ");
        return '<li class="vision-inspection-observation"><p>' + esc(entry.text) + "</p>" +
          '<p class="vision-inspection-meta">' + esc(where) +
          (entry.mark_number != null ? " · " + esc(t("vision-inspect-callout-number",
            "Mark {number}", { number: entry.mark_number })) : "") +
          (entry.author ? " · " + esc(entry.author) : "") + "</p></li>";
      }).join("") + "</ul></section>";
  }

  function render(report) {
    var data = report || {};
    var views = viewsOf(data);
    var summary = data.summary || {};
    var html = '<div class="vision-inspection-report" data-inspection-id="' + esc(data.id) + '">' +
      '<header class="vision-inspection-report-head"><h3>' +
      esc(t("vision-inspect-report-title", "Inspection report")) + "</h3>" +
      '<p class="vision-inspection-reference"><span>' +
      esc(t("vision-inspect-reference", "Reference")) + "</span>: <strong>" +
      esc(data.reference || "") + "</strong></p>" +
      '<p class="vision-inspection-report-state" role="status">' + esc(textOf(data)) +
      "</p></header>" +
      '<p class="vision-inspection-analysis-note">' + esc(analysisNote(data)) + "</p>" +
      '<div class="vision-inspection-report-views">' +
      views.map(renderView).join("") + "</div>" +
      '<div class="vision-inspection-review">' +
      renderEntries(data.pending, t("vision-inspect-status-pending", "Needs review"), "pending") +
      renderEntries(data.reviewed, t("vision-inspect-status-confirmed", "Confirmed"), "confirmed") +
      "</div>" +
      '<p class="vision-inspection-summary">' +
      esc(t("vision-inspect-summary", "{confirmed} confirmed · {pending} pending · {views} view(s)",
        { confirmed: summary.confirmed || 0, pending: summary.pending || 0, views: summary.views || 0 })) +
      "</p>" +
      '<p class="vision-inspection-disclaimer">' +
      esc(t("vision-inspect-disclaimer",
        "This record describes what was observed. It does not decide liability, repair cost or a final outcome.")) +
      "</p></div>";
    return html;
  }

  function receipt(report) {
    var data = report || {};
    var lines = [
      t("vision-inspect-report-title", "Inspection report"),
      t("vision-inspect-reference", "Reference") + ": " + (data.reference || ""),
      textOf(data),
      analysisNote(data),
      ""
    ];
    lines.push(t("vision-inspect-status-confirmed", "Confirmed") + ": " + (data.reviewed || []).length);
    (data.reviewed || []).forEach(function (entry) {
      lines.push("  - " + entry.text + " (" + [entry.view, entry.view_name].filter(Boolean).join(" · ") + ")");
    });
    lines.push(t("vision-inspect-status-pending", "Needs review") + ": " + (data.pending || []).length);
    (data.pending || []).forEach(function (entry) {
      lines.push("  - " + entry.text + " (" + [entry.view, entry.view_name].filter(Boolean).join(" · ") + ")");
    });
    lines.push("", t("vision-inspect-disclaimer",
      "This record describes what was observed. It does not decide liability, repair cost or a final outcome."));
    return lines.join("\n");
  }

  var PRINT_CSS = [
    "body{font:14px/1.5 system-ui,sans-serif;color:#111;background:#fff;margin:24px}",
    "h3,h4{margin:0 0 8px}",
    ".vision-inspection-report-head{border-bottom:1px solid #999;padding-bottom:8px;margin-bottom:12px}",
    ".vision-inspection-report-views{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:16px}",
    ".vision-inspection-figure{margin:0;break-inside:avoid}",
    ".vision-inspection-stage{position:relative;display:block;background:#f4f4f4}",
    ".vision-inspection-stage img{display:block;width:100%;height:auto}",
    ".vision-inspection-annotations{position:absolute;inset:0}",
    ".vision-inspection-callout{position:absolute;border:2px solid #b00020;box-sizing:border-box}",
    ".vision-inspection-callout-number{position:absolute;top:-10px;left:-10px;background:#b00020;color:#fff;border-radius:50%;width:20px;height:20px;text-align:center;font:12px/20px system-ui,sans-serif}",
    ".vision-inspection-callouts{padding-left:20px;margin:6px 0}",
    ".vision-inspection-view-state,.vision-inspection-meta,.vision-inspection-analysis-note{color:#444}",
    ".vision-inspection-review{display:grid;grid-template-columns:1fr 1fr;gap:16px;margin-top:16px}",
    ".vision-inspection-disclaimer{border-top:1px solid #999;padding-top:8px;margin-top:16px;font-weight:600}",
    "@media print{a{color:inherit;text-decoration:none}.vision-inspection-view{break-inside:avoid}}"
  ].join("\n");

  function printDocument(report) {
    var title = t("vision-inspect-report-title", "Inspection report") + " · " +
      ((report && report.reference) || "");
    var lang = (global.document && global.document.documentElement &&
      global.document.documentElement.lang) || "en";
    return "<!doctype html><html lang=\"" + esc(lang) + "\"><head><meta charset=\"utf-8\">" +
      "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">" +
      "<title>" + esc(title) + "</title><style>" + PRINT_CSS + "</style></head>" +
      "<body>" + render(report) + "</body></html>";
  }

  function filename(report) {
    var id = String((report && report.id) || "inspection").replace(/[^a-zA-Z0-9-]+/g, "-");
    var stamp = String((report && report.generated_at) || new Date().toISOString()).slice(0, 10);
    return "inspection-" + id + "-" + stamp + ".html";
  }

  global.GBVisionReport = {
    render: render,
    receipt: receipt,
    printDocument: printDocument,
    filename: filename,
    analysisNote: analysisNote,
    textOf: textOf
  };
})(typeof window !== "undefined" ? window : globalThis);
