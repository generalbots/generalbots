/* #3071 — deal attachments.
 *
 * The record drawer already renders the deal (`data-entity="opportunity"`,
 * `data-id`). This module appends a document section to it: the file is
 * uploaded to the bot Drive (`scope: "bot"`), then registered against the deal
 * so every collaborator of the branch sees the same document and opens the
 * same object. The registry row is branch-scoped server-side; the Drive object
 * keeps its own permissions.
 */
"use strict";
(function () {
    var panel = document.getElementById("record-detail-panel");
    if (!panel) return;

    var mountedId = null;
    var busy = false;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function headers(json) {
        if (window.authHeaders) return window.authHeaders(json);
        return json ? { "Content-Type": "application/json" } : {};
    }

    function currentDeal() {
        var detail = panel.querySelector(".record-detail[data-id]");
        if (!detail) return null;
        var entity = detail.getAttribute("data-entity") || "";
        if (entity !== "opportunity" && entity !== "deal") return null;
        var id = detail.getAttribute("data-id") || "";
        if (!id) return null;
        return { id: id, entity: entity };
    }

    function apiPath(deal) {
        return "/api/crm/opportunities/" + encodeURIComponent(deal.id) + "/attachments";
    }

    function safeName(name) {
        return String(name || "file")
            .replace(/[\\/:*?"<>|]+/g, "-")
            .replace(/^\.+/, "")
            .slice(0, 120) || "file";
    }

    function readableSize(bytes) {
        var size = Number(bytes) || 0;
        if (size >= 1048576) return (size / 1048576).toFixed(1) + " MB";
        if (size >= 1024) return Math.round(size / 1024) + " KB";
        return size + " B";
    }

    function buildSection() {
        var section = document.createElement("section");
        section.id = "crm-attachments-section";
        section.className = "crm-attachments";

        var head = document.createElement("div");
        head.className = "crm-list-header";
        var title = document.createElement("strong");
        title.textContent = t("crm-attachments", "Attachments");
        var add = document.createElement("label");
        add.className = "crm-form-btn primary";
        add.setAttribute("role", "button");
        add.setAttribute("tabindex", "0");
        add.textContent = t("crm-attachment-add", "Add file");
        var input = document.createElement("input");
        input.type = "file";
        input.hidden = true;
        input.id = "crm-attachment-input";
        add.appendChild(input);
        head.appendChild(title);
        head.appendChild(add);

        var status = document.createElement("div");
        status.className = "text-muted";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.id = "crm-attachments-status";

        var list = document.createElement("div");
        list.className = "crm-attachment-list";
        list.id = "crm-attachment-list";

        section.appendChild(head);
        section.appendChild(status);
        section.appendChild(list);

        input.addEventListener("change", function () {
            var file = input.files && input.files[0];
            if (file) upload(file);
            input.value = "";
        });
        add.addEventListener("keydown", function (event) {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                input.click();
            }
        });

        return section;
    }

    function showStatus(message) {
        var status = document.getElementById("crm-attachments-status");
        if (status) status.textContent = message || "";
    }

    function renderItems(deal, items) {
        var list = document.getElementById("crm-attachment-list");
        if (!list) return;
        list.textContent = "";
        if (!items.length) {
            var empty = document.createElement("div");
            empty.className = "text-muted";
            empty.textContent = t("crm-attachment-empty", "No attachments yet");
            list.appendChild(empty);
            return;
        }
        items.forEach(function (item) {
            var row = document.createElement("div");
            row.className = "crm-attachment-row";

            var open = document.createElement("button");
            open.type = "button";
            open.className = "crm-attachment-open";
            open.textContent = item.name;
            open.addEventListener("click", function () {
                openAttachment(item);
            });

            var meta = document.createElement("span");
            meta.className = "text-muted";
            meta.textContent = readableSize(item.size) + (item.uploaded_by ? " · " + item.uploaded_by : "");

            var remove = document.createElement("button");
            remove.type = "button";
            remove.className = "crm-form-btn secondary";
            remove.textContent = t("crm-attachment-delete", "Delete attachment");
            remove.addEventListener("click", function () {
                removeAttachment(deal, item);
            });

            row.appendChild(open);
            row.appendChild(meta);
            row.appendChild(remove);
            list.appendChild(row);
        });
    }

    function refresh(deal) {
        fetch(apiPath(deal), { headers: headers() })
            .then(function (response) {
                if (!response.ok) return Promise.reject(response.status);
                return response.json();
            })
            .then(function (items) {
                renderItems(deal, Array.isArray(items) ? items : []);
            })
            .catch(function (status) {
                showStatus(t("error-attachment-not-stored", "The file could not be saved in Drive.") + " (" + status + ")");
            });
    }

    function openAttachment(item) {
        fetch("/api/files/download-inline", {
            method: "POST",
            headers: headers(true),
            body: JSON.stringify({ scope: "bot", path: item.object_key }),
        })
            .then(function (response) {
                if (!response.ok) return Promise.reject(response.status);
                return response.blob();
            })
            .then(function (blob) {
                var url = URL.createObjectURL(blob);
                window.open(url, "_blank", "noopener");
                setTimeout(function () { URL.revokeObjectURL(url); }, 60000);
            })
            .catch(function (status) {
                showStatus(t("error-attachment-not-read", "The file could not be stored or read.") + " (" + status + ")");
            });
    }

    function attach(deal, file) {
        var path = "crm/" + deal.id + "/" + Date.now() + "-" + safeName(file.name);
        return fetch("/api/files/write", {
            method: "POST",
            headers: headers(true),
            body: JSON.stringify({ scope: "bot", path: path, content: file.data }),
        })
            .then(function (response) {
                if (!response.ok) return Promise.reject(response.status);
                return fetch(apiPath(deal), {
                    method: "POST",
                    headers: headers(true),
                    body: JSON.stringify({
                        name: file.name,
                        path: path,
                        mime: file.type,
                        size: file.size,
                    }),
                });
            })
            .then(function (response) {
                if (!response.ok) return Promise.reject(response.status);
                showStatus("");
                refresh(deal);
            });
    }

    function upload(file) {
        var deal = currentDeal();
        if (!deal || busy) return;
        busy = true;
        showStatus(t("crm-loading", "Loading…"));
        var reader = new FileReader();
        reader.onload = function () {
            var dataUrl = String(reader.result || "");
            var content = dataUrl.indexOf(",") >= 0 ? dataUrl.split(",")[1] : "";
            attach(deal, { name: file.name, type: file.type, size: file.size, data: content })
                .catch(function (status) {
                    showStatus(t("error-attachment-not-stored", "The file could not be saved in Drive.") + " (" + (status || "") + ")");
                })
                .then(function () { busy = false; });
        };
        reader.onerror = function () {
            busy = false;
            showStatus(t("error-attachment-not-read", "The file could not be stored or read."));
        };
        reader.readAsDataURL(file);
    }

    function removeAttachment(deal, item) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(
                t("crm-attachment-delete", "Delete attachment") + ": " + item.name,
                function () { deleteAttachment(item.id); },
                function () {}
            );
            return;
        }
        if (typeof window.gbLogError === "function") {
            window.gbLogError(new Error("GBModal unavailable"), "deleteAttachment");
        }
        return;
        fetch(apiPath(deal) + "/" + encodeURIComponent(item.id), {
            method: "DELETE",
            headers: headers(),
        })
            .then(function (response) {
                if (!response.ok) return Promise.reject(response.status);
                refresh(deal);
            })
            .catch(function (status) {
                showStatus(t("error-attachment-not-read", "The file could not be stored or read.") + " (" + status + ")");
            });
    }

    function mount() {
        var deal = currentDeal();
        if (!deal) {
            mountedId = null;
            return;
        }
        if (mountedId === deal.id) return;
        var existing = document.getElementById("crm-attachments-section");
        if (existing) existing.remove();
        var host = panel.querySelector(".record-detail-body") || panel.querySelector(".record-detail") || panel;
        host.appendChild(buildSection());
        mountedId = deal.id;
        refresh(deal);
    }

    new MutationObserver(mount).observe(panel, { childList: true, subtree: true });
    mount();
})();
