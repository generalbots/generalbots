"use strict";

/* #4663 — Compress-to-ZIP and destination-picker dialogs. */
(function () {
    function ui() {
        return window.DriveArchiveUi;
    }

    function promptDestination() {
        var u = ui();
        return new Promise(function (resolve) {
            u.ensureStyles();
            var overlay = u.el("div", "gb-archive-overlay");
            var box = u.el("div", "gb-archive-dialog");
            box.setAttribute("role", "dialog");
            box.setAttribute("aria-modal", "true");
            var head = u.el("div", "gb-archive-dialog-head");
            head.appendChild(u.el("h3", "gb-archive-dialog-title",
                u.t("drive-archive-extract-to", "Extract to…")));
            box.appendChild(head);
            var body = u.el("div", "gb-archive-dialog-body");
            var label = u.el("label", "gb-archive-field",
                u.t("drive-archive-extract-destination", "Destination folder"));
            var input = u.el("input", "gb-archive-input");
            input.type = "text";
            input.value = u.currentFolder();
            input.placeholder = u.t("drive-archive-destination-placeholder", "Current folder");
            label.appendChild(input);
            body.appendChild(label);
            var actions = u.el("div", "gb-archive-dialog-actions");
            var cancel = u.el("button", "gb-archive-btn", u.t("drive-archive-cancel", "Cancel"));
            cancel.type = "button";
            var confirm = u.el("button", "gb-archive-btn is-primary",
                u.t("drive-archive-extract-all", "Extract all"));
            confirm.type = "button";
            actions.appendChild(cancel);
            actions.appendChild(confirm);
            box.appendChild(body);
            box.appendChild(actions);
            overlay.appendChild(box);
            document.body.appendChild(overlay);
            var keyHandler = function (event) {
                if (event.key === "Escape") {
                    event.preventDefault();
                    u.closeOverlay(overlay, keyHandler);
                    resolve(null);
                }
            };
            document.addEventListener("keydown", keyHandler, true);
            cancel.addEventListener("click", function () {
                u.closeOverlay(overlay, keyHandler);
                resolve(null);
            });
            overlay.addEventListener("click", function (event) {
                if (event.target === overlay) {
                    u.closeOverlay(overlay, keyHandler);
                    resolve(null);
                }
            });
            confirm.addEventListener("click", function () {
                var value = String(input.value || "").trim();
                u.closeOverlay(overlay, keyHandler);
                resolve(value);
            });
            input.focus();
        });
    }

    function openCompressDialog(selection, bucket) {
        var u = ui();
        if (!u || !window.DriveArchiveApi) return;
        u.ensureStyles();
        var files = (selection && selection.files) || [];
        var folders = (selection && selection.folders) || [];
        if (!files.length && !folders.length) {
            u.notify(u.t("drive-archive-reason-no-entries",
                "No extractable entries were selected."), "warning");
            return;
        }
        var overlay = u.el("div", "gb-archive-overlay");
        overlay.id = "gb-archive-compress-dialog";
        var box = u.el("div", "gb-archive-dialog");
        box.setAttribute("role", "dialog");
        box.setAttribute("aria-modal", "true");
        box.setAttribute("aria-labelledby", "gb-archive-compress-title");
        var head = u.el("div", "gb-archive-dialog-head");
        var title = u.el("h3", "gb-archive-dialog-title",
            u.t("drive-archive-compress-title", "Compress to ZIP"));
        title.id = "gb-archive-compress-title";
        head.appendChild(title);
        var close = u.el("button", "gb-archive-icon-btn", "\u00d7");
        close.type = "button";
        close.setAttribute("aria-label", u.t("drive-archive-close", "Close"));
        head.appendChild(close);
        box.appendChild(head);

        var form = u.el("form", "gb-archive-form");
        var nameField = u.el("label", "gb-archive-field",
            u.t("drive-archive-name-label", "Archive name"));
        var nameInput = u.el("input", "gb-archive-input");
        nameInput.type = "text";
        nameInput.value = u.defaultArchiveName(files, folders);
        nameInput.placeholder = u.t("drive-archive-name-placeholder", "archive.zip");
        nameField.appendChild(nameInput);
        var destField = u.el("label", "gb-archive-field",
            u.t("drive-archive-destination-label", "Destination folder"));
        var destInput = u.el("input", "gb-archive-input");
        destInput.type = "text";
        destInput.value = u.currentFolder();
        destInput.placeholder = u.t("drive-archive-destination-placeholder", "Current folder");
        destField.appendChild(destInput);
        var conflictField = u.el("label", "gb-archive-field",
            u.t("drive-archive-conflict-label", "If a file already exists"));
        var conflict = u.el("select", "gb-archive-input");
        [
            ["keep_both", u.t("drive-archive-conflict-keep-both", "Keep both")],
            ["overwrite", u.t("drive-archive-conflict-replace", "Replace existing")],
            ["fail", u.t("drive-archive-conflict-fail", "Stop and ask")]
        ].forEach(function (pair) {
            var option = u.el("option", null, pair[1]);
            option.value = pair[0];
            conflict.appendChild(option);
        });
        conflictField.appendChild(conflict);
        form.appendChild(nameField);
        form.appendChild(destField);
        form.appendChild(conflictField);
        var status = u.el("p", "gb-archive-status", "");
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.setAttribute("aria-atomic", "true");
        form.appendChild(status);
        var actions = u.el("div", "gb-archive-dialog-actions");
        var cancel = u.el("button", "gb-archive-btn", u.t("drive-archive-cancel", "Cancel"));
        cancel.type = "button";
        var submit = u.el("button", "gb-archive-btn is-primary",
            u.t("drive-archive-compress-action", "Compress"));
        submit.type = "submit";
        var show = u.el("button", "gb-archive-btn is-primary",
            u.t("drive-archive-show-in-drive", "Show in Drive"));
        show.type = "button";
        show.hidden = true;
        var retry = u.el("button", "gb-archive-btn", u.t("drive-archive-retry", "Retry"));
        retry.type = "button";
        retry.hidden = true;
        actions.appendChild(cancel);
        actions.appendChild(retry);
        actions.appendChild(show);
        actions.appendChild(submit);
        form.appendChild(actions);
        box.appendChild(form);
        overlay.appendChild(box);
        document.body.appendChild(overlay);
        var lastFolder = destInput.value;
        var keyHandler = function (event) {
            if (event.key === "Escape") {
                event.preventDefault();
                u.closeOverlay(overlay, keyHandler);
            }
        };
        document.addEventListener("keydown", keyHandler, true);
        close.addEventListener("click", function () { u.closeOverlay(overlay, keyHandler); });
        cancel.addEventListener("click", function () { u.closeOverlay(overlay, keyHandler); });
        overlay.addEventListener("click", function (event) {
            if (event.target === overlay) u.closeOverlay(overlay, keyHandler);
        });
        show.addEventListener("click", function () {
            u.closeOverlay(overlay, keyHandler);
            u.reloadFolder(lastFolder, bucket);
        });
        async function runCompress() {
            var name = String(nameInput.value || "").trim();
            var destination = String(destInput.value || "").trim();
            lastFolder = destination;
            if (!name) {
                status.textContent = u.t("drive-archive-reason-invalid-name",
                    "The archive name or entry path is invalid.");
                nameInput.focus();
                return;
            }
            var payload = {
                bucket: u.resolveBucket(bucket),
                paths: files,
                folders: folders,
                destination: destination,
                name: name,
                base: u.currentFolder(),
                conflict_policy: conflict.value || "keep_both"
            };
            status.textContent = u.t("drive-archive-compress-progress", "Creating ZIP archive…");
            submit.disabled = true;
            retry.hidden = true;
            show.hidden = true;
            try {
                var result = await window.DriveArchiveApi.compress(payload);
                status.textContent = u.t("drive-archive-compress-success",
                    "ZIP archive created in Drive");
                submit.hidden = true;
                retry.hidden = true;
                show.hidden = false;
                cancel.textContent = u.t("drive-archive-close", "Close");
                u.notify(u.t("drive-archive-compress-success",
                    "ZIP archive created in Drive"), "success");
                u.reloadFolder(destination, bucket);
                return result;
            } catch (error) {
                status.textContent = u.reasonMessage(error);
                submit.disabled = false;
                retry.hidden = false;
                return null;
            }
        }
        form.addEventListener("submit", function (event) {
            if (event && typeof event.preventDefault === "function") event.preventDefault();
            runCompress();
        });
        retry.addEventListener("click", function () { runCompress(); });
        nameInput.focus();
    }

    window.DriveArchiveDialog = {
        promptDestination: promptDestination,
        openCompressDialog: openCompressDialog
    };
})();
