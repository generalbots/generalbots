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
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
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
        if (button) button.disabled = true;
        try {
            const url = `/api/people/export.${format}?${exportParameters()}`;
            const response = await fetch(url, { headers: scope.authHeaders({}) });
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
            if (button) button.disabled = false;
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
                console[kind === "error" ? "error" : "info"](message);
            }
        }

        // Stable identity for de-duplication: a normalized email first, then
        // name + phone. A row without either key stays in review instead of
        // being imported twice or vanishing silently.
        function identityKeys(contact) {
            const email = String(contact.email || "").trim().toLowerCase();
            if (email) return ["email:" + email];
            const name = [contact.firstName, contact.lastName]
                .map((part) => String(part || "").trim().toLowerCase())
                .filter(Boolean).join(" ");
            const phone = String(contact.phone || contact.mobile || "")
                .replace(/[^0-9+]/g, "");
            return name && phone ? ["person:" + name + "|" + phone] : [];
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
            const explain = document.createElement("p");
            explain.textContent = peopleT("people-import-review-desc",
                "These rows have no email or phone, so they cannot be matched or de-duplicated. Add them manually.");
            const list = document.createElement("ul");
            // Every unclassified row stays visible for review; the list
            // scrolls inside the notice instead of silently dropping rows.
            rows.forEach((row) => {
                const item = document.createElement("li");
                item.textContent = peopleT("people-import-review-row", "Line {line}: {values}", {
                    line: row.line,
                    values: row.values || "",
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
            host.append(title, explain, list, dismiss);
            host.hidden = false;
        }

        window.importCsv = async function(event) {
            const file = event.target.files && event.target.files[0];
            if (!file) return;
            const reader = new FileReader();
            reader.onload = async (e) => {
                const text = String(e.target.result || "");
                const lines = text.split(/\r?\n/).filter((l) => l.trim());
                if (lines.length < 2) return;
                const headers = parseCsvLine(lines[0]).map((h) => h.toLowerCase().trim());
                const known = new Set();
                let knownContacts = state.contacts || [];
                try {
                    // The grid may be filtered or paged; de-duplicate against
                    // the full directory, not only the visible rows.
                    const data = await apiFetch("/api/people/directory?limit=500");
                    const list = Array.isArray(data) ? data : (data.items || data.contacts || []);
                    knownContacts = list.map(normalizeContact);
                } catch (error) {
                    console.error("Directory preload for import de-duplication failed", error);
                }
                knownContacts.forEach((contact) => {
                    identityKeys(contact).forEach((key) => known.add(key));
                });
                const review = [];
                let imported = 0;
                let duplicates = 0;
                for (let i = 1; i < lines.length; i++) {
                    const cols = parseCsvLine(lines[i]);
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
                        title: row["title"] || row["job title"] || "",
                    };
                    const keys = identityKeys(data);
                    if (!keys.length) {
                        review.push({
                            line: i + 1,
                            values: [data.firstName, data.lastName, data.email, data.phone, data.company]
                                .filter(Boolean).join(" · ") || lines[i].slice(0, 120),
                        });
                        continue;
                    }
                    if (keys.some((key) => known.has(key))) {
                        duplicates++;
                        continue;
                    }
                    try {
                        await apiFetch("", {
                            method: "POST",
                            body: JSON.stringify(toSnakeBody(data)),
                        });
                        keys.forEach((key) => known.add(key));
                        imported++;
                    } catch (err) {
                        console.error("CSV import row failed", err);
                        review.push({
                            line: i + 1,
                            values: peopleT("people-import-review-error", "Could not be saved ({reason})", {
                                reason: err.message,
                            }),
                        });
                    }
                }
                state.importReview = review;
                renderImportReview(review);
                showPeopleIoNotice(peopleT("people-import-summary",
                    "Imported {imported}, skipped {duplicates} duplicates, {review} need review.",
                    { imported: imported, duplicates: duplicates, review: review.length }), "success");
                await loadContacts();
            };
            reader.readAsText(file);
        }

        window.parseCsvLine = function(line) {
            const out = [];
            let cur = "";
            let inQ = false;
            for (let i = 0; i < line.length; i++) {
                const ch = line[i];
                if (inQ) {
                    if (ch === '"' && line[i + 1] === '"') {
                        cur += '"';
                        i++;
                    } else if (ch === '"') {
                        inQ = false;
                    } else {
                        cur += ch;
                    }
                } else if (ch === '"') {
                    inQ = true;
                } else if (ch === ",") {
                    out.push(cur);
                    cur = "";
                } else {
                    cur += ch;
                }
            }
            out.push(cur);
            return out;
        }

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
