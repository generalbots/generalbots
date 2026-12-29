"use strict";

(function () {
    const scope = window.__peopleScope || {};
    const state = scope.state;
    const API_BASE = scope.API_BASE;
    const loadContacts = scope.loadContacts;
    const showContact = scope.showContact;
    const openAddContact = scope.openAddContact;
    const editContact = scope.editContact;
    const closeContactPanel = scope.closeContactPanel;
    const closeModal = scope.closeModal;
    const saveContact = scope.saveContact;
    const deleteContact = scope.deleteContact;
    const startChat = scope.startChat;
    const sendEmail = scope.sendEmail;
    const scheduleMeeting = scope.scheduleMeeting;
    const apiFetch = scope.apiFetch;
    const toSnakeBody = scope.toSnakeBody;
    const normalizeContact = scope.normalizeContact;
    const contactsQuery = scope.contactsQuery;

    function peopleT(key, fallback, params) {
        const values = params || {};
        const translated = typeof window.gbT === "function"
            ? window.gbT(key, fallback, values) : fallback;
        let text = translated == null ? String(fallback) : String(translated);
        Object.keys(values).forEach(function (name) {
            const escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
            text = text.replace(new RegExp("\\{\\s*\\$?" + escapedName + "\\s*\\}", "g"), String(values[name]));
        });
        return text;
    }

    function exportParameters() {
        const params = contactsQuery ? contactsQuery() : new URLSearchParams();
        if (state.activeLetter && state.activeLetter !== "all") {
            params.set("letter", state.activeLetter);
        }
        return params.toString();
    }

    function exportFileName(format, headers) {
        const disposition = headers.get("Content-Disposition") || "";
        const match = /filename="([^"]+)"/.exec(disposition);
        if (match) return match[1];
        return format === "zip" ? "contacts.zip" : "contacts.csv";
    }

    async function downloadPeopleExport(format, button) {
        if (!state.canManagePeople || button?.disabled) return;
        if (button) {
            button.dataset.exporting = "true";
            button.disabled = true;
        }
        try {
            const url = `/api/people/export.${format}?${exportParameters()}`;
            const response = await fetch(url, { headers: scope.authHeaders({}) });
            if (response.status === 401 || response.status === 403) {
                scope.updatePeopleAccess(response);
                const [key, fallback] = scope.loadMessage(response.status);
                showPeopleIoNotice(peopleT(key, fallback), "error");
                return;
            }
            if (!response.ok) {
                showPeopleIoNotice(peopleT("people-export-failed", "Export failed (HTTP {status})", { status: response.status }), "error");
                return;
            }
            const total = response.headers.get("X-Total-Count") || "0";
            const blob = await response.blob();
            const objectUrl = URL.createObjectURL(blob);
            const link = document.createElement("a");
            link.href = objectUrl;
            link.download = exportFileName(format, response.headers);
            document.body.appendChild(link);
            link.click();
            link.remove();
            URL.revokeObjectURL(objectUrl);
            showPeopleIoNotice(peopleT("people-export-done", "Exported {count} contacts", { count: total }), "success");
        } catch (error) {
            console.error("People export failed", error);
            showPeopleIoNotice(peopleT("people-export-failed", "Export failed (HTTP {status})", { status: "?" }), "error");
        } finally {
            if (button) {
                delete button.dataset.exporting;
                button.disabled = !state.canManagePeople;
            }
        }
    }

    window.exportCsv = function(button) {
        return downloadPeopleExport("csv", button || document.getElementById("adv-search-export-csv"));
    }

    window.exportPack = function(button) {
        return downloadPeopleExport("zip", button || document.getElementById("adv-search-export-pack"));
    }

        function showPeopleIoNotice(message, kind) {
            if (window.GBToasts && typeof window.GBToasts.show === "function") {
                window.GBToasts.show("People", message, kind || "info");
            } else if (typeof showToast === "function") {
                showToast(message, kind || "info");
            } else {
                const review = document.getElementById("people-import-review");
                if (!review) return;
                let notice = document.getElementById("people-io-status");
                if (!notice) {
                    notice = document.createElement("div");
                    notice.id = "people-io-status";
                    notice.className = "people-status";
                    notice.setAttribute("role", "status");
                    review.before(notice);
                }
                notice.textContent = message;
            }
        }

        function renderImportReview(rows) {
            const host = document.getElementById("people-import-review");
            if (!host) return;
            host.replaceChildren();
            if (!rows.length) {
                host.hidden = true;
                return;
            }
            const title = document.createElement("h3");
            title.textContent = peopleT("people-import-review-title", "Imports to review");
            host.append(title);
            const missingIdentity = peopleT("people-import-review-desc",
                "These rows have no email or phone, so they cannot be matched or de-duplicated. Add them manually.");
            const hasFailures = rows.some(row => row.saveFailed);
            if (!hasFailures) {
                const explain = document.createElement("p");
                explain.textContent = missingIdentity;
                host.append(explain);
            }
            const list = document.createElement("ul");
            // Every unclassified row stays visible for review; the list
            // scrolls inside the notice instead of silently dropping rows.
            rows.forEach((row) => {
                const item = document.createElement("li");
                item.textContent = peopleT("people-import-review-row", "Line {line}: {values}", {
                    line: row.line,
                    values: hasFailures && !row.saveFailed ? row.values + " — " + missingIdentity : row.values,
                });
                list.append(item);
            });
            const dismiss = document.createElement("button");
            dismiss.type = "button";
            dismiss.className = "btn btn-secondary";
            dismiss.textContent = peopleT("people-import-review-dismiss", "Dismiss");
            dismiss.addEventListener("click", () => {
                state.importReview = [];
                renderImportReview([]);
            });
            host.append(list, dismiss);
            host.hidden = false;
        }

        function parseCsvRecords(text) {
            const input = String(text || "");
            const records = [];
            let fields = [];
            let field = "";
            let inQuotes = false;
            let line = 1;
            let recordLine = 1;
            function pushRecord() {
                fields.push(field);
                records.push({ line: recordLine, fields: fields });
                fields = [];
                field = "";
            }
            for (let i = 0; i < input.length; i++) {
                const ch = input[i];
                if (inQuotes) {
                    if (ch === '"' && input[i + 1] === '"') {
                        field += '"';
                        i++;
                    } else if (ch === '"') {
                        inQuotes = false;
                    } else if (ch === "\r" || ch === "\n") {
                        field += "\n";
                        if (ch === "\r" && input[i + 1] === "\n") i++;
                        line++;
                    } else {
                        field += ch;
                    }
                    continue;
                }
                if (ch === '"' && field === "") {
                    inQuotes = true;
                } else if (ch === ",") {
                    fields.push(field);
                    field = "";
                } else if (ch === "\r" || ch === "\n") {
                    pushRecord();
                    if (ch === "\r" && input[i + 1] === "\n") i++;
                    line++;
                    recordLine = line;
                } else {
                    field += ch;
                }
            }
            if (inQuotes) return { records: [], errorLine: recordLine };
            if (field || fields.length) pushRecord();
            return { records: records, errorLine: 0 };
        }

        window.importCsv = async function(event) {
            const file = event.target.files && event.target.files[0];
            if (!file) return;
            event.target.value = "";
            state.importReview = [];
            renderImportReview([]);
            const reader = new FileReader();
            reader.onerror = () => showPeopleIoNotice(peopleT("error-file-read", "Failed to read file: {message}", {
                message: reader.error?.name || peopleT("error-unknown", "An unknown error occurred."),
            }), "error");
            reader.onload = async (e) => {
                const text = String(e.target.result || "");
                const parsed = parseCsvRecords(text);
                if (parsed.errorLine) {
                    showPeopleIoNotice(peopleT("people-import-csv-invalid",
                        "CSV has an unclosed quoted field starting at line {line}.", { line: parsed.errorLine }), "error");
                    return;
                }
                const records = parsed.records.filter((record) => record.fields.some((field) => String(field).trim()));
                if (!records.length) {
                    showPeopleIoNotice(peopleT("error-file-empty", "The uploaded file is empty."), "error");
                    return;
                }
                const headers = records[0].fields.map((h) => h.toLowerCase().trim());
                const known = new Set();
                let knownContacts = state.contacts || [];
                try {
                    // Preload one unfiltered page. The server also checks identity on create.
                    const data = await apiFetch("/api/people/directory?limit=500");
                    const list = Array.isArray(data) ? data : (data.items || data.contacts || []);
                    knownContacts = list.map(normalizeContact);
                } catch (error) {
                    console.error("Directory preload for import de-duplication failed", error);
                }
                knownContacts.filter(Boolean).forEach((contact) => {
                    const key = scope.contactIdentityKey(contact);
                    if (key) known.add(key);
                });
                const review = [];
                let imported = 0;
                let duplicates = 0;
                for (let i = 1; i < records.length; i++) {
                    const cols = records[i].fields;
                    const row = {};
                    headers.forEach((h, idx) => {
                        row[h] = cols[idx];
                    });
                    const data = {
                        firstName: row["first name"] || row["firstname"] || row["first_name"] || "",
                        lastName: row["last name"] || row["lastname"] || row["last_name"] || "",
                        email: row["email"] || "",
                        phone: row["phone"] || "",
                        company: row["company"] || "",
                        title: row["job_title"] || row["title"] || row["job title"] || "",
                    };
                    const key = scope.contactIdentityKey(data);
                    if (!key && !String(data.email).trim() && !/[0-9]/.test(data.phone)) {
                        review.push({
                            line: records[i].line,
                            values: [data.firstName, data.lastName, data.email, data.phone, data.company]
                                .filter(Boolean).join(" · ") || records[i].fields.join(", ").slice(0, 120),
                        });
                        continue;
                    }
                    if (known.has(key)) {
                        duplicates++;
                        continue;
                    }
                    try {
                        const result = await scope.createDirectoryContact(toSnakeBody(data));
                        if (result.status === 201) imported++;
                        else duplicates++;
                        if (key) known.add(key);
                    } catch (err) {
                        const reason = peopleT(...scope.loadMessage(err?.status, "error-unexpected",
                            "An unexpected error occurred. Please try again."));
                        review.push({
                            saveFailed: true,
                            line: records[i].line,
                            values: peopleT("people-import-review-error", "Could not be saved ({reason})", {
                                reason: reason,
                            }),
                        });
                    }
                }
                state.importReview = review;
                renderImportReview(review);
                showPeopleIoNotice(peopleT("people-import-summary",
                    "Imported {imported}, skipped {duplicates} duplicates, {review} need review.",
                    { imported: imported, duplicates: duplicates, review: review.length }), review.some(row => row.saveFailed) ? "error" : "success");
                await loadContacts();
            };
            reader.readAsText(file);
        }

        window.parseCsvLine = function(line) {
            const parsed = parseCsvRecords(line);
            return parsed.errorLine || !parsed.records.length ? [] : parsed.records[0].fields;
        };
        window.parseCsvRecords = parseCsvRecords;

        window.advancedSearch = function() {
            const f = state.filters;
            const q = (document.getElementById("people-search") || {}).value || "";
            f.name = q.toLowerCase();
            loadContacts();
        }

        window.mergeContacts = async function(id1, id2) {
            if (window.__peopleScope && typeof window.__peopleScope.mergeContacts === "function") {
                return window.__peopleScope.mergeContacts(id1, id2);
            }
        }

        window.showContact = showContact;
        window.openAddContact = openAddContact;
        window.editContact = editContact;
        window.closeContactPanel = closeContactPanel;
        window.closeModal = closeModal;
        window.saveContact = saveContact;
        window.deleteContact = deleteContact;
        window.startChat = startChat;
        window.sendEmail = sendEmail;
        window.scheduleMeeting = scheduleMeeting;
})();
