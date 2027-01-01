"use strict";

/* #4541 — Historical proposals and contracts importer. Safe DOM only. */
(function () {
    var state = { busy: false };

    function t(key, fallback) {
        return typeof window.gbT === "function" ? (window.gbT(key, fallback) || fallback) : fallback;
    }

    function headers(json) {
        var extra = json ? { "Content-Type": "application/json" } : {};
        var token = (document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (token) extra["X-CSRF-Token"] = decodeURIComponent(token[1]);
        return typeof window.authHeaders === "function" ? window.authHeaders(extra) : extra;
    }

    function request(url, options) {
        var fetcher = window.GBSession && window.GBSession.fetch
            ? window.GBSession.fetch.bind(window.GBSession)
            : window.fetch.bind(window);
        return fetcher(url, options || {});
    }

    function element(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text != null) node.textContent = text;
        return node;
    }

    function clear(node) {
        while (node && node.firstChild) node.removeChild(node.firstChild);
    }

    function setStatus(text, isError) {
        var status = document.getElementById("xrm-historical-status");
        if (!status) return;
        status.textContent = text || "";
        status.classList.toggle("is-error", Boolean(isError));
    }

    function setBusy(busy) {
        state.busy = busy;
        ["xrm-historical-preview", "xrm-historical-apply", "xrm-historical-file-btn"].forEach(function (id) {
            var button = document.getElementById(id);
            if (button) button.disabled = busy;
        });
    }

    function parseError() {
        return { error: t("xrm-historical-parse-error", "The inventory must be valid JSON with a files array.") };
    }

    function readInventory() {
        var textarea = document.getElementById("xrm-historical-inventory");
        var raw = textarea ? String(textarea.value || "").trim() : "";
        if (!raw) {
            return { error: t("xrm-historical-file-required", "Choose a JSON file or paste the inventory.") };
        }
        var parsed;
        try {
            parsed = JSON.parse(raw);
        } catch (error) {
            return parseError();
        }
        var files = Array.isArray(parsed) ? parsed : (parsed && Array.isArray(parsed.files) ? parsed.files : null);
        if (!files) return parseError();
        var bucketInput = document.getElementById("xrm-historical-bucket");
        var bucket = bucketInput ? String(bucketInput.value || "").trim() : "";
        if (!bucket && parsed && typeof parsed.archive_bucket === "string") bucket = parsed.archive_bucket.trim();
        return { files: files, bucket: bucket || null };
    }

    function summaryRows(report) {
        return [
            ["xrm-historical-scanned", "Scanned", report.scanned],
            ["xrm-historical-planned", "Planned", report.planned],
            ["xrm-historical-applied", "Imported", report.applied],
            ["xrm-historical-already", "Already imported", report.already_imported]
        ];
    }

    function appendList(host, key, fallback, items, useAlert) {
        if (!Array.isArray(items) || !items.length) return;
        host.appendChild(element("h4", "lead-detail-subtitle", t(key, fallback) + " (" + items.length + ")"));
        var list = element("ul", "xrm-historical-list");
        if (useAlert) list.setAttribute("role", "alert");
        items.forEach(function (item) {
            list.appendChild(element("li", "", String(item)));
        });
        host.appendChild(list);
    }

    function renderSummary(host, report) {
        var table = element("table", "xrm-table");
        table.setAttribute("aria-label", t("xrm-historical-heading", "Historical proposals & contracts"));
        var tbody = element("tbody");
        summaryRows(report).forEach(function (row) {
            var tr = element("tr");
            tr.appendChild(element("th", "", t(row[0], row[1])));
            tr.appendChild(element("td", "", String(row[2] == null ? 0 : row[2])));
            tbody.appendChild(tr);
        });
        table.appendChild(tbody);
        host.appendChild(table);
    }

    function renderRecords(host, report) {
        if (!Array.isArray(report.records) || !report.records.length) return;
        host.appendChild(element("h4", "lead-detail-subtitle", t("xrm-historical-records", "Imported records")));
        var table = element("table", "xrm-table");
        var head = element("thead");
        var headRow = element("tr");
        [
            ["xrm-historical-path", "Drive path"],
            ["xrm-historical-account", "Account"],
            ["xrm-historical-deal", "Deal"],
            ["xrm-historical-attachment", "Archive attachment"]
        ].forEach(function (column) {
            headRow.appendChild(element("th", "", t(column[0], column[1])));
        });
        head.appendChild(headRow);
        var body = element("tbody");
        report.records.forEach(function (record) {
            var row = element("tr");
            var path = element("td", "", String(record.path || ""));
            if (record.confidential) {
                path.appendChild(element("span", "xrm-historical-badge",
                    " · " + t("xrm-historical-confidential", "Confidential")));
            }
            row.appendChild(path);
            row.appendChild(element("td", "", String(record.account_id || "")));
            row.appendChild(element("td", "", String(record.deal_id || "")));
            row.appendChild(element("td", "", String(record.attachment_id || "")));
            body.appendChild(row);
        });
        table.appendChild(head);
        table.appendChild(body);
        host.appendChild(table);
    }

    function renderReport(report, mode) {
        var host = document.getElementById("xrm-historical-report");
        if (!host) return;
        clear(host);
        var wrapper = element("div", "xrm-historical-report");
        renderSummary(wrapper, report);
        var proposals = Array.isArray(report.proposals) ? report.proposals : [];
        appendList(wrapper, "xrm-historical-planned", "Planned", proposals.map(function (row) {
            return row.account + " → " + row.deal + " · " + row.path;
        }), false);
        appendList(wrapper, "xrm-historical-review", "Missing amount or date", proposals
            .filter(function (row) { return row.needs_review; })
            .map(function (row) { return row.path; }), false);
        appendList(wrapper, "xrm-historical-unmatched", "Unmatched paths", report.unmatched, false);
        appendList(wrapper, "xrm-historical-duplicates", "Duplicate paths", report.duplicates, false);
        appendList(wrapper, "xrm-historical-sensitive", "Confidential files skipped", report.sensitive, false);
        appendList(wrapper, "xrm-historical-errors", "Errors", report.errors, true);
        renderRecords(wrapper, report);
        if (mode === "apply" && (!Array.isArray(report.records) || !report.records.length) && !report.already_imported) {
            wrapper.appendChild(element("p", "text-muted", t("xrm-historical-empty", "No records imported.")));
        }
        host.appendChild(wrapper);
    }

    function run(mode) {
        if (state.busy) return;
        var inventory = readInventory();
        if (inventory.error) {
            setStatus(inventory.error, true);
            return;
        }
        setBusy(true);
        setStatus(t(mode === "apply" ? "xrm-historical-running" : "xrm-historical-loading",
            mode === "apply" ? "Importing…" : "Checking inventory…"), false);
        request("/api/xrm/historical/import", {
            method: "POST",
            headers: headers(true),
            body: JSON.stringify({
                mode: mode === "apply" ? "apply" : "dry_run",
                files: inventory.files,
                archive_bucket: inventory.bucket
            })
        }).then(function (response) {
            if (!response.ok) return Promise.reject(new Error("HTTP " + response.status));
            return response.json();
        }).then(function (report) {
            setBusy(false);
            setStatus(t(mode === "apply" ? "xrm-historical-done" : "xrm-historical-preview-done",
                mode === "apply" ? "Import finished." : "Preview ready."), false);
            renderReport(report || {}, mode);
        }).catch(function (error) {
            setBusy(false);
            setStatus(t("xrm-historical-request-failed", "Historical import failed. Try again."), true);
            if (window.gbLogError) window.gbLogError(error, "xrm:historical-import");
        });
    }

    document.addEventListener("click", function (event) {
        if (event.target.closest("#xrm-historical-preview")) {
            run("dry_run");
            return;
        }
        if (event.target.closest("#xrm-historical-apply")) {
            run("apply");
            return;
        }
        if (event.target.closest("#xrm-historical-file-btn")) {
            var input = document.getElementById("xrm-historical-file");
            if (input) input.click();
        }
    });

    document.addEventListener("change", function (event) {
        var input = event.target.closest("#xrm-historical-file");
        if (!input || !input.files || !input.files[0]) return;
        var file = input.files[0];
        var textarea = document.getElementById("xrm-historical-inventory");
        if (!textarea) return;
        if (typeof file.text === "function") {
            file.text().then(function (text) {
                textarea.value = text;
                setStatus("", false);
            }).catch(function () {
                setStatus(t("xrm-historical-parse-error", "The inventory must be valid JSON with a files array."), true);
            });
        }
        input.value = "";
    });

    window.loadXrmHistorical = function () {
        if (window.i18n && typeof window.i18n.translatePage === "function") window.i18n.translatePage();
    };
})();
