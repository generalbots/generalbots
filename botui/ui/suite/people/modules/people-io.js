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
    const contactsQuery = scope.contactsQuery;

    function peopleT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    /* #3118 — the export used to serialise `state.contacts`, i.e. whatever the
     * browser had already loaded (the first 50 rows) with a 6-column layout and
     * no filter but the name box. It now asks the server for every matching
     * row, streaming the download with the caller's token. */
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

        function confirmPeopleIoAction(message, title) {
            if (window.GBModal && typeof window.GBModal.confirm === "function") {
                return new Promise((resolve) => {
                    try {
                        window.GBModal.confirm(message, title || "Confirm", () => resolve(true), () => resolve(false));
                    } catch (e) {
                        console.error("GBModal.confirm failed", e);
                        resolve(false);
                    }
                });
            }
            return Promise.resolve(false);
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
                let imported = 0;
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
                    if (!data.firstName && !data.email) continue;
                    try {
                        await apiFetch("", {
                            method: "POST",
                            body: JSON.stringify(toSnakeBody(data)),
                        });
                        imported++;
                    } catch (err) {
                        console.error("CSV import row failed", err);
                    }
                }
                showPeopleIoNotice(`Imported ${imported} contacts`, "success");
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
            const confirmed = await confirmPeopleIoAction("Merge these contacts? The first contact will be kept.", "Confirm");
            if (!confirmed) return;
            try {
                await apiFetch(`/${id1}`, {
                    method: "PUT",
                    body: JSON.stringify(toSnakeBody({
                        mergeInto: id2,
                        mergedAt: new Date().toISOString(),
                    })),
                });
                await loadContacts();
            } catch (err) {
                console.error("Merge failed", err);
                showPeopleIoNotice("Merge failed: " + err.message, "error");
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
        window.advancedSearch = advancedSearch;
        window.exportCsv = exportCsv;
        window.exportPack = exportPack;
        window.importCsv = importCsv;
        window.mergeContacts = mergeContacts;
})();
