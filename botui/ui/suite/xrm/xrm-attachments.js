"use strict";
(function () {
    var panel = document.getElementById("record-detail-panel");
    if (!panel) return;

    var PREVIEWABLE = ["pdf", "png", "jpg", "jpeg", "gif", "webp"];

    var mountedId = null;
    var busy = false;

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    function headers(json) {
        var extra = json ? { "Content-Type": "application/json" } : {};
        if (window.authHeaders) return window.authHeaders(extra);
        return extra;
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
        return "/api/xrm/opportunities/" + encodeURIComponent(deal.id) + "/attachments";
    }

    function limitName(name) {
        if (name.length <= 120) return name;
        var dot = name.lastIndexOf(".");
        var extension = dot > 0 && name.length - dot <= 12 ? name.slice(dot) : "";
        return name.slice(0, 120 - extension.length) + extension;
    }

    function storedName(name) {
        var base = String(name || "file").split(/[\\/]/).pop() || "file";
        var cleaned = base
            .replace(/[\u0000-\u001f\u007f"'<>|?*]/g, "")
            .replace(/[^\p{L}\p{N}._\- ]/gu, "_")
            .trim();
        if (!cleaned || /^\.+$/.test(cleaned)) return "file";
        return limitName(cleaned);
    }

    function readableSize(bytes) {
        var size = Number(bytes) || 0;
        if (size >= 1048576) return (size / 1048576).toFixed(1) + " MB";
        if (size >= 1024) return Math.round(size / 1024) + " KB";
        return size + " B";
    }

    function extensionOf(item) {
        var name = String(item.name || item.object_key || "");
        var dot = name.lastIndexOf(".");
        return dot >= 0 ? name.slice(dot + 1).toLowerCase() : "";
    }

    function buildSection() {
        var section = document.createElement("section");
        section.id = "xrm-attachments-section";
        section.className = "xrm-attachments";

        var head = document.createElement("div");
        head.className = "xrm-list-header";
        var title = document.createElement("strong");
        title.textContent = t("xrm-attachments", "Attachments");
        var add = document.createElement("label");
        add.className = "xrm-form-btn primary";
        add.setAttribute("role", "button");
        add.setAttribute("tabindex", "0");
        add.textContent = t("xrm-attachment-add", "Add file");
        var input = document.createElement("input");
        input.type = "file";
        input.hidden = true;
        input.id = "xrm-attachment-input";
        add.appendChild(input);
        head.appendChild(title);
        head.appendChild(add);

        var status = document.createElement("div");
        status.className = "text-muted";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.id = "xrm-attachments-status";

        var list = document.createElement("div");
        list.className = "xrm-attachment-list";
        list.id = "xrm-attachment-list";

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
        var status = document.getElementById("xrm-attachments-status");
        if (status) status.textContent = message || "";
    }

    function renderItems(deal, items) {
        var list = document.getElementById("xrm-attachment-list");
        if (!list) return;
        list.textContent = "";
        if (!items.length) {
            var empty = document.createElement("div");
            empty.className = "text-muted";
            empty.textContent = t("xrm-attachment-empty", "No attachments yet");
            list.appendChild(empty);
            return;
        }
        items.forEach(function (item) {
            var row = document.createElement("div");
            row.className = "xrm-attachment-row";

            var open = document.createElement("button");
            open.type = "button";
            open.className = "xrm-attachment-open";
            open.textContent = item.name;
            open.addEventListener("click", function () {
                openAttachment(item);
            });

            var meta = document.createElement("span");
            meta.className = "text-muted";
            meta.textContent = readableSize(item.size) + (item.uploaded_by ? " · " + item.uploaded_by : "");

            var remove = document.createElement("button");
            remove.type = "button";
            remove.className = "xrm-form-btn secondary";
            remove.textContent = t("xrm-attachment-delete", "Delete attachment");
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
                showStatus("");
                renderItems(deal, Array.isArray(items) ? items : []);
            })
            .catch(function (status) {
                showStatus(t("error-network", "Network error", { message: status }));
            });
    }

    function saveBlob(url, name) {
        var link = document.createElement("a");
        link.href = url;
        link.download = name || "attachment";
        link.rel = "noopener";
        document.body.appendChild(link);
        link.click();
        link.remove();
    }

    function openAttachment(item) {
        var preview = PREVIEWABLE.indexOf(extensionOf(item)) >= 0;
        var target = preview ? window.open("about:blank", "_blank") : null;
        if (target) target.opener = null;
        showStatus(t("xrm-loading", "Loading…"));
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
                showStatus("");
                var url = URL.createObjectURL(blob);
                if (target && !target.closed) {
                    target.location.replace(url);
                } else {
                    saveBlob(url, item.name);
                }
                setTimeout(function () { URL.revokeObjectURL(url); }, 60000);
            })
            .catch(function (status) {
                if (target && !target.closed) target.close();
                showStatus(
                    t("error-file-not-found", "File not found", { filename: item.name }) + " (" + status + ")"
                );
            });
    }

    function attach(deal, file) {
        var path = "xrm/" + deal.id + "/" + Date.now() + "-" + storedName(file.name);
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
        showStatus(t("xrm-loading", "Loading…"));
        var reader = new FileReader();
        reader.onload = function () {
            var dataUrl = String(reader.result || "");
            var content = dataUrl.indexOf(",") >= 0 ? dataUrl.split(",")[1] : "";
            attach(deal, { name: file.name, type: file.type, size: file.size, data: content })
                .catch(function (status) {
                    showStatus(
                        t("error-attachment-not-stored", "The file could not be saved in Drive.") + " (" + (status || "") + ")"
                    );
                })
                .then(function () { busy = false; });
        };
        reader.onerror = function () {
            busy = false;
            showStatus(t("error-attachment-not-read", "The file could not be stored or read."));
        };
        reader.readAsDataURL(file);
    }

    function deleteAttachment(deal, item) {
        fetch(apiPath(deal) + "/" + encodeURIComponent(item.id), {
            method: "DELETE",
            headers: headers(),
        })
            .then(function (response) {
                if (!response.ok) return Promise.reject(response.status);
                refresh(deal);
            })
            .catch(function (status) {
                showStatus(t("error-file-not-found", "File not found", { filename: item.name }) + " (" + status + ")");
            });
    }

    function removeAttachment(deal, item) {
        var message = t("xrm-attachment-delete", "Delete attachment") + ": " + item.name;
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(message, function () { deleteAttachment(deal, item); });
            return;
        }
        deleteAttachment(deal, item);
    }

    function mount() {
        var deal = currentDeal();
        if (!deal) {
            mountedId = null;
            return;
        }
        if (mountedId === deal.id) return;
        var existing = document.getElementById("xrm-attachments-section");
        if (existing) existing.remove();
        var host = panel.querySelector(".record-detail-body") || panel.querySelector(".record-detail") || panel;
        host.appendChild(buildSection());
        mountedId = deal.id;
        refresh(deal);
    }

    new MutationObserver(mount).observe(panel, { childList: true, subtree: true });
    mount();
})();
