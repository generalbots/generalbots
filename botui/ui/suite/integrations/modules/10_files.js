"use strict";
(function (namespace) {
    function tr(key, fallback) { return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback; }
    function esc(value) { return namespace.escapeHtml(value); }
    function api(url, options) {
        return fetch(url, Object.assign({ credentials: "same-origin", headers: { "Content-Type": "application/json" } }, options || {}))
            .then(function (response) { return response.json().catch(function () { return {}; }).then(function (body) { if (!response.ok) throw new Error(body.message || body.code || response.statusText); return body; }); });
    }
    function install(root) {
        if (root.dataset.filesReady === "true") return;
        root.dataset.filesReady = "true";
        var provider = root.querySelector("[data-files-provider]"), query = root.querySelector("[data-files-search]"), drive = root.querySelector("[data-sharepoint-drive]"), list = root.querySelector("[data-files-list]"), status = root.querySelector("[data-files-status]"), selected = new Map(), folder = { id: "root", name: tr("integrations-files-root", "My files") }, canWrite = false;
        function setStatus(message) { status.textContent = message; }
        function refreshSelection() {
            var bytes = Array.from(selected.values()).reduce(function (total, item) { return total + item.size_bytes; }, 0);
            root.querySelector("[data-files-selection]").textContent = tr("integrations-files-selected", "{count} selected · {size} bytes").replace("{count}", selected.size).replace("{size}", bytes);
            root.querySelector("[data-files-import]").disabled = !selected.size || !canWrite;
        }
        function browse() {
            var slug = provider.value, params = new URLSearchParams();
            if (folder.id !== "root") params.set("folder_id", folder.id);
            if (query.value.trim()) params.set("q", query.value.trim());
            if (slug === "sharepoint") { if (!drive.value.trim()) { setStatus(tr("integrations-files-library-required", "Enter a SharePoint library ID to browse.")); return; } params.set("drive_id", drive.value.trim()); }
            setStatus(tr("integrations-files-loading", "Loading files…")); list.innerHTML = "";
            api("/api/external-drives/" + slug + "/browse?" + params.toString()).then(function (body) {
                canWrite = body.can_write === true;
                var items = body.items || [];
                list.innerHTML = items.map(function (item) {
                    var id = esc(item.id), name = esc(item.name), isFolder = item.is_folder === true || item.mime_type === "application/vnd.google-apps.folder";
                    var bytes = Number.isFinite(item.size_bytes) && item.size_bytes >= 0 ? item.size_bytes : 0;
                    return '<div class="integrations-files-row" role="option" aria-selected="false" data-file-id="' + id + '" data-file-size-bytes="' + bytes + '"><input type="checkbox" data-file-select aria-label="' + name + '"><button type="button" data-file-open="' + id + '" data-file-name="' + name + '" data-file-folder="' + isFolder + '">' + name + '</button><span>' + esc(item.mime_type || "File") + '</span><span>' + bytes + '</span><button type="button" data-file-preview="' + id + '" data-file-name="' + name + '" data-file-type="' + esc(item.mime_type || "") + '">' + esc(tr("integrations-files-preview", "Details")) + '</button></div>';
                }).join("");
                root.querySelector("[data-files-breadcrumb]").textContent = folder.name;
                setStatus(tr("integrations-files-count", "{count} items").replace("{count}", items.length)); refreshSelection();
            }).catch(function (error) { canWrite = false; refreshSelection(); setStatus(error.message + " · " + tr("integrations-files-reconnect", "Reconnect the provider and try again.")); });
        }
        root.querySelector("[data-files-browse]").addEventListener("click", browse);
        root.addEventListener("click", function (event) { var tab = event.target.closest('[data-tab="files"]'); if (tab) browse(); });
        provider.addEventListener("change", function () { folder = { id: "root", name: tr("integrations-files-root", "My files") }; drive.closest("[data-sharepoint-drive-field]").hidden = provider.value !== "sharepoint"; selected.clear(); refreshSelection(); browse(); });
        query.addEventListener("keydown", function (event) { if (event.key === "Enter") browse(); });
        list.addEventListener("change", function (event) {
            var row = event.target.closest("[data-file-id]");
            if (!row) return;
            var id = row.dataset.fileId;
            if (event.target.checked) {
                selected.set(id, {
                    id: id,
                    name: row.querySelector("[data-file-open]").dataset.fileName,
                    size_bytes: Number(row.dataset.fileSizeBytes)
                });
            } else {
                selected.delete(id);
            }
            row.setAttribute("aria-selected", String(event.target.checked));
            refreshSelection();
        });
        list.addEventListener("click", function (event) {
            var open = event.target.closest("[data-file-open]"), preview = event.target.closest("[data-file-preview]");
            if (open && open.dataset.fileFolder === "true") { folder = { id: open.dataset.fileOpen, name: open.dataset.fileName }; browse(); }
            if (preview) root.querySelector("[data-files-preview]").textContent = preview.dataset.fileName + " · " + (preview.dataset.fileType || tr("integrations-files-unknown-type", "Unknown type"));
        });
        root.querySelector("[data-files-import]").addEventListener("click", function () {
            var slug = provider.value, endpoint = "/api/external-drives/" + slug + "/import", destination = root.querySelector("[data-files-destination]").value.trim(), prefix = root.querySelector("[data-files-prefix]").value.trim();
            if (slug === "sharepoint") { setStatus(tr("integrations-files-import-unavailable", "SharePoint file import is not available yet.")); return; }
            if (!destination || !selected.size) { setStatus(tr("integrations-files-import-needs-destination", "Choose a destination and select files.")); return; }
            var jobs = root.querySelector("[data-files-jobs]"); jobs.textContent = "";
            Array.from(selected.values()).reduce(function (chain, item) { return chain.then(function () {
                return api(endpoint, { method: "POST", body: JSON.stringify({ remote_id: item.id, destination_bucket: destination, destination_prefix: prefix }) }).then(function (job) {
                    var line = document.createElement("p"); line.textContent = item.name + ": " + (job.status || "queued"); jobs.appendChild(line);
                    if (!job.job_id) return;
                    function poll() { return api("/api/external-drives/transfers/" + encodeURIComponent(job.job_id)).then(function (result) { line.textContent = item.name + ": " + (result.status || "running"); if (["completed", "failed", "partial"].indexOf(result.status) === -1) return new Promise(function (resolve) { window.setTimeout(resolve, 1500); }).then(poll); }); }
                    return poll();
                });
            }); }, Promise.resolve()).then(function () { setStatus(tr("integrations-files-import-done", "Import jobs finished.")); }).catch(function (error) { setStatus(error.message); });
        });
        var link = new URLSearchParams(window.location.search), linkedProvider = link.get("provider"), linkedFolder = link.get("folder");
        if (["gdrive", "onedrive", "sharepoint"].indexOf(linkedProvider) !== -1) provider.value = linkedProvider;
        if (linkedFolder) folder = { id: linkedFolder, name: tr("integrations-files-linked-folder", "Linked folder") };
        drive.closest("[data-sharepoint-drive-field]").hidden = provider.value !== "sharepoint";
        namespace.installFiles = install;
    }
    namespace.installFiles = install;
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
