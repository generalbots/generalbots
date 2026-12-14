function sanitizeDocsExportHtml(html) {
    if (typeof window.docsSanitizeDocHtml === "function") return window.docsSanitizeDocHtml(html);
    return String(html === null || html === undefined ? "" : html)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function docsActiveArticle() {
    var active = document.activeElement;
    var scope = active && active.closest ? active.closest("[id^=window-body-docs]") : null;
    var windows = Array.prototype.slice.call(
        document.querySelectorAll("[id^=window-body-docs]")
    );
    if (!scope) {
        scope = windows.filter(function (el) { return el.offsetParent !== null; })[0] ||
            windows[0] || document;
    }
    return scope.querySelector("#doc-content") ||
        scope.querySelector("article[contenteditable]") ||
        document.querySelector("#doc-content") ||
        document.querySelector("article[contenteditable]");
}
function openDocComments() {
    if (!window.GBCollabComments) return;
    var article = docsActiveArticle();
    var docId = (article && article.dataset && article.dataset.docId) || "current";
    var title = (document.getElementById("docTitle") && document.getElementById("docTitle").value) || "Document";
    window.GBCollabComments.open({
        resourceType: "docs",
        resourceId: String(docId),
        title: "Comments on " + title,
        includeChildren: true,
    });
}
function bindDocsBadge() {
    if (!window.GBCollabComments || !window.GBCollabComments.bindBadge) return;
    var btn = document.getElementById("commentsBtn");
    var article = docsActiveArticle();
    if (!btn || !article) return;
    var docId = (article.dataset && article.dataset.docId) || "current";
    window.GBCollabComments.bindBadge(btn, {
        resourceType: "docs",
        resourceId: String(docId),
        includeChildren: true,
    });
}
function openDocVersions() {
    if (!window.GBCollabVersions) return;
    var article = docsActiveArticle();
    var docId = (article && article.dataset && article.dataset.docId) || "current";
    var title = (document.getElementById("docTitle") && document.getElementById("docTitle").value) || "Document";
    window.GBCollabVersions.open({
        resourceType: "docs",
        resourceId: String(docId),
        title: "Version history — " + title,
        onRestore: function (content) {
            var a = docsActiveArticle();
            if (!a) return;
            var safe = sanitizeDocsExportHtml(content);
            a.innerHTML = safe;
            scheduleSave(a.dataset.docId, safe);
        }
    });
}
function docsShareNotice(message) {
    if (window.GBSuite && window.GBSuite.toast) {
        window.GBSuite.toast(message, "warn");
        return;
    }
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(docsT("action-share", "Share"), message, "warn");
    }
}
function openDocShare() {
    if (!window.GBCollabShare) return;
    var article = docsActiveArticle();
    var docId = (article && article.dataset && article.dataset.docId) || "current";
    var blank = typeof docsIsBlankDocUnsaved === "function" && docsIsBlankDocUnsaved(article);
    if (String(docId) === "current" || String(docId).indexOf("vm-") === 0 || blank) {
        docsShareNotice(
            docsT("docs-share-save-first", "Save the document before sharing it.")
        );
        return;
    }
    var title = (document.getElementById("docTitle") && document.getElementById("docTitle").value) || "Document";
    window.GBCollabShare.open({
        resourceType: "docs",
        resourceId: String(docId),
        title: "Share " + title,
    });
}
function openDocActivity() {
    if (!window.GBCollabActivity) return;
    var article = docsActiveArticle();
    var docId = (article && article.dataset && article.dataset.docId) || "current";
    var title = (document.getElementById("docTitle") && document.getElementById("docTitle").value) || "Document";
    window.GBCollabActivity.open({
        resourceType: "docs",
        resourceId: String(docId),
        title: "Activity on " + title,
    });
}
function startDocConflictWatch() {
    if (!window.GBCollabConflict) return;
    var article = docsActiveArticle();
    var docId = (article && article.dataset && article.dataset.docId) || "current";
    window.GBCollabConflict.start({
        resourceType: "docs",
        resourceId: String(docId)
    });
}
document.addEventListener("htmx:afterSwap", function (e) {
    if (e.target.id === "docs-content") {
        setTimeout(bindDocsBadge, 0);
        setTimeout(function () { if (typeof checkDocDraftOnLoad === "function") checkDocDraftOnLoad(); }, 0);
        setTimeout(startDocConflictWatch, 0);
    }
    if (e.target.id === "docs-panel-body") {
        var panelsTab = document.querySelector('[data-sidebar-tab="panels"]');
        if (panelsTab) panelsTab.click();
    }
});
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", function () { setTimeout(bindDocsBadge, 50); setTimeout(startDocConflictWatch, 50); });
else setTimeout(bindDocsBadge, 50);

function gbDocsSaveBlob(blob, name) {
    var link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = name;
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(function () { URL.revokeObjectURL(link.href); }, 4000);
}
function GBDocsExport(format, id, opts) {
    var options = opts || {};
    function settle(outcome) { if (typeof options.onSettle === "function") options.onSettle(outcome); }
    if (window.DocsPageNumbers && typeof window.DocsPageNumbers.prepareExport === "function") {
        var pageNotice = window.DocsPageNumbers.prepareExport(format);
        if (pageNotice && window.GBToasts) {
            GBToasts.show(docsT("action-export", "Export"), pageNotice, "warn");
        }
    }
    var token = (typeof getGBAccessToken === "function" && getGBAccessToken()) ||
        window.localStorage.getItem("gb-access-token") ||
        window.sessionStorage.getItem("gb-access-token") || "";
    var headers = token ? { Authorization: "Bearer " + token } : {};
    var fetchOptions = { headers: headers };
    if (options.signal) fetchOptions.signal = options.signal;
    if (typeof options.onStart === "function") options.onStart();
    var exportFidelity = null;
    fetch("/api/docs/export/" + encodeURIComponent(format) + "?id=" + encodeURIComponent(id), fetchOptions)
        .then(function (response) {
            if (response.status === 401 || response.status === 403) {
                var denial = new Error("denied");
                denial.denied = true;
                throw denial;
            }
            if (!response.ok) throw new Error("HTTP " + response.status);
            // #3270 — the DOCX export says whether the stored package was
            // patched or rebuilt; carry that into the visible notice.
            if (response.headers && typeof response.headers.get === "function") {
                exportFidelity = response.headers.get("x-gb-docx-fidelity");
            }
            return response.blob();
        })
        .then(function (blob) {
            var title = (document.getElementById("docTitle") && document.getElementById("docTitle").value) ||
                "document";
            var slug = title.replace(/[^\w\-]+/g, "_").replace(/_+/g, "_").replace(/^_|_$/g, "") || "document";
            var filename = slug + "." + format;
            gbDocsSaveBlob(blob, filename);
            if (window.GBOfficeSaveNotice) {
                window.GBOfficeSaveNotice.fromHeaders(
                    exportFidelity ? { "x-gb-docx-fidelity": exportFidelity } : {},
                    { filename: filename, app: "docs" }
                );
            }
            settle("success");
        })
        .catch(function (error) {
            if (options.signal && options.signal.aborted) { settle("cancelled"); return; }
            if (error && error.denied) {
                if (window.GBToasts) {
                    GBToasts.show(
                        docsT("action-export", "Export"),
                        docsT("docs-export-denied", "You do not have permission to export this document."),
                        "error",
                    );
                }
                settle("error");
                return;
            }
            var article = document.querySelector("[id^=window-body-docs] #doc-content") ||
                document.querySelector("#doc-content");
            var html = article ? article.innerHTML : "";
            if (!html) {
                if (window.GBToasts) GBToasts.show("Export", "Nothing to export yet.", "error");
                settle("error");
                return;
            }
            if (format === "pdf") {
                var printHtml = "<!doctype html><html><head><meta charset='utf-8'><title>Print</title><style>@page{size:A4;margin:20mm;}body{font:11pt/1.45 Helvetica,Arial,sans-serif;color:var(--id-ink);}h1{font-size:18pt;}h2{font-size:14pt;}h3{font-size:12.5pt;}h1,h2,h3,h4,h5,h6{break-after:avoid;page-break-after:avoid;}ol,ul{margin:0 0 6pt 18pt;padding:0;}li{margin:0 0 2pt;}p{margin:0 0 5pt;}.gb-doc-page-break,hr.gb-page-break{break-after:page;page-break-after:always;border:0;height:0;margin:0;padding:0;}.gb-doc-page-break::after{content:none;}</style></head><body>" + html + "</body></html>";
                gbPrintHtml(printHtml);
                settle("fallback");
                return;
            }
            var fallbackTitle = (document.getElementById("docTitle") && document.getElementById("docTitle").value) ||
                "document";
            var fallbackSlug = fallbackTitle.replace(/[^\w\-]+/g, "_").replace(/_+/g, "_").replace(/^_|_$/g, "") || "document";
            if (window.GBToasts) GBToasts.show("Export", "This document has no stored copy yet, so the editor content was saved as HTML.", "info");
            gbDocsSaveBlob(new Blob([html], { type: "text/html" }), fallbackSlug + ".html");
            settle("fallback");
        });
}
window.GBDocsExport = GBDocsExport;

function GBDocsApplyTemplateByName(name) {
    var token = (typeof getGBAccessToken === "function" && getGBAccessToken()) ||
        window.localStorage.getItem("gb-access-token") ||
        window.sessionStorage.getItem("gb-access-token") || "";
    var headers = { "Content-Type": "application/json" };
    if (token) headers.Authorization = "Bearer " + token;
    fetch("/api/docs/template/" + encodeURIComponent(name), { headers: headers })
        .then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        })
        .then(function (doc) {
            return fetch("/api/docs/save", {
                method: "POST",
                headers: headers,
                body: JSON.stringify({ id: doc.id, title: doc.title, content: doc.content }),
            }).then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return doc;
            });
        })
        .then(function (doc) {
            var scope = document.querySelector("[id^=window-body-docs]") || document;
            var article = scope.querySelector("#doc-content");
            var title = scope.querySelector("#docTitle");
            if (title) title.value = doc.title || docsT("docs-untitled", "Untitled Document");
            if (article) {
                article.innerHTML = sanitizeDocsExportHtml(doc.content || "");
                if (article.dataset) article.dataset.docId = doc.id;
            }
            var modal = scope.querySelector("#template-modal") ||
                document.getElementById("template-modal");
            if (modal) modal.remove();
        })
        .catch(function (error) {
            if (window.GBToasts) GBToasts.show(docsT("docs-forms-templates", "Templates"), docsT("docs-template-failed", "Template could not be applied."), "error");
        });
}

function GBDocsApplyTemplate(event) {
    event.preventDefault();
    var form = event.target;
    var select = form.querySelector('[name="template"]');
    var name = (select && select.value) || (form.dataset && form.dataset.template) || "blank";
    GBDocsApplyTemplateByName(name);
    return false;
}
window.GBDocsApplyTemplateByName = GBDocsApplyTemplateByName;
window.GBDocsApplyTemplate = GBDocsApplyTemplate;
function GBDocsFindReplace(event) {
    event.preventDefault();
    var form = event.target;
    var find = form.querySelector('[name="find"]');
    var replace = form.querySelector('[name="replace"]');
    var needle = find ? find.value : "";
    if (!needle) return false;
    var replacement = replace ? replace.value : "";
    var scope = form.closest ? (form.closest("[id^=window-body-docs]") || document) : document;
    var article = scope.querySelector("#doc-content");
    if (!article) return false;
    var count = 0;
    var walker = document.createTreeWalker(article, NodeFilter.SHOW_TEXT);
    var nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    nodes.forEach(function (node) {
        if (node.nodeValue && node.nodeValue.indexOf(needle) !== -1) {
            count += node.nodeValue.split(needle).length - 1;
            node.nodeValue = node.nodeValue.split(needle).join(replacement);
        }
    });
    var output = form.querySelector("#find-replace-results");
    if (output) {
        output.textContent = docsT(
            "docs-export-replacements",
            count + " replacement(s) applied.",
            { count: count },
        );
    }
    if (typeof scheduleSave === "function" && article.dataset && article.dataset.docId) {
        scheduleSave(article.dataset.docId, article.innerHTML);
    }
    return false;
}
window.GBDocsFindReplace = GBDocsFindReplace;
function GBDocsCloseModal(element) {
    var modal = element.closest ? element.closest(".dc-modal") : null;
    if (modal) {
        modal.remove();
        return;
    }
    var container = document.getElementById("docs-modal-container");
    if (container) container.innerHTML = "";
}
window.GBDocsCloseModal = GBDocsCloseModal;

function gbDocsEscape(value) {
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}
function GBDocsCompare(event) {
    event.preventDefault();
    var form = event.target;
    var original = form.dataset ? form.dataset.originalDocId : "";
    var input = form.querySelector('[name="modified_doc_id"]');
    var modified = input ? input.value.trim() : "";
    var output = form.querySelector("#compare-result");
    if (!output) return false;
    if (!original || !modified) {
        output.textContent = docsT(
            "docs-compare-ids-required",
            "Both document ids are required.",
        );
        return false;
    }
    var token = (typeof getGBAccessToken === "function" && getGBAccessToken()) ||
        window.localStorage.getItem("gb-access-token") ||
        window.sessionStorage.getItem("gb-access-token") || "";
    var headers = { "Content-Type": "application/json" };
    if (token) headers.Authorization = "Bearer " + token;
    output.textContent = docsT("docs-compare-running", "Comparing…");
    fetch("/api/docs/compare", {
        method: "POST",
        headers: headers,
        body: JSON.stringify({ original_doc_id: original, modified_doc_id: modified }),
    })
        .then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        })
        .then(function (data) {
            var comparison = data.comparison || {};
            var summary = comparison.summary || {};
            var differences = comparison.differences || [];
            var html = '<div style="padding:6px 0;color:var(--id-ink);font-weight:600;">' +
                (summary.total_changes || 0) + " change(s) · +" +
                (summary.insertions || 0) + " / −" + (summary.deletions || 0) +
                " / ~" + (summary.modifications || 0) + "</div>";
            if (!differences.length) {
                html += '<div style="padding:8px;color:var(--id-muted);">' +
                    docsT("docs-compare-no-differences", "No differences found.") +
                    "</div>";
            } else {
                html += '<div style="max-height:40vh;overflow:auto;">';
                differences.slice(0, 200).forEach(function (diff) {
                    var before = diff.original_text || "";
                    var after = diff.modified_text || "";
                    html += '<div style="padding:6px;border-bottom:1px solid var(--id-line);">' +
                        '<div style="color:var(--id-muted);font-size: var(--id-text-xs);">' +
                        gbDocsEscape(diff.diff_type) + " @ " + (diff.position || 0) + "</div>" +
                        (before ? '<div style="color:var(--id-danger-text);text-decoration:line-through;">' + gbDocsEscape(before) + "</div>" : "") +
                        (after ? '<div style="color:var(--id-success-text);">' + gbDocsEscape(after) + "</div>" : "") +
                        "</div>";
                });
                html += "</div>";
            }
            output.innerHTML = html;
        })
        .catch(function (error) {
            output.textContent = docsT(
                "docs-compare-failed",
                "Compare failed: " + error.message,
                { error: error.message },
            );
        });
    return false;
}
window.GBDocsCompare = GBDocsCompare;

function GBDocsRefreshTrackChanges() {
    var view = document.querySelector("#doc-view[data-id]");
    var article = document.querySelector("article[data-doc-id]");
    var id = (view && view.getAttribute("data-id")) ||
        (article && article.dataset ? article.dataset.docId : "") || "";
    if (!id) return;
    var token = (typeof getGBAccessToken === "function" && getGBAccessToken()) ||
        window.localStorage.getItem("gb-access-token") ||
        window.sessionStorage.getItem("gb-access-token") || "";
    var headers = { "Content-Type": "application/json" };
    if (token) headers.Authorization = "Bearer " + token;
    fetch("/suite/docs/fragments/track-changes", {
        method: "POST",
        headers: headers,
        body: JSON.stringify({ id: id }),
    })
        .then(function (response) { return response.text(); })
        .then(function (html) {
            var panel = document.getElementById("docs-panel-body");
            if (panel) panel.innerHTML = html;
        })
        .catch(function (err) {
            console.debug("[gb-docs] Track-changes panel refresh failed:", err);
        });
}
window.GBDocsRefreshTrackChanges = GBDocsRefreshTrackChanges;


