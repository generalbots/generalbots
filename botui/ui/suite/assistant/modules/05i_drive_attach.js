"use strict";

// "Attach from Drive" in the assistant composer (#3290).
//
// The icon beside the paperclip opens the picker shared with chat
// (chat/chat-drive-picker.js) and the downloaded bytes join the same pending
// list a file chosen from disk does — 05_composer.js owns that list, its 50 MB
// guard, the chips, their removal and the send path, so a Drive file reaches the
// turn exactly like a local one.
(function () {
    var A = window.GBAssistant;

    function addPickedFile(file) {
        if (!file) { return; }
        var limit = A.pendingFileLimit || 0;
        if (limit && file.size > limit) {
            A.renderError(A.t("attach.too-big",
                "File too large (50 MB per file limit): ") +
                file.name + " (" + A.fmtBytes(file.size) + ")");
            A.focusComposerInput();
            return;
        }
        if (A.isPendingFile(file)) {
            // Nothing to add: the chip is already on screen. Name it, because the
            // click produced no visible change once the dialog went away.
            A.announce(A.t("attach.duplicate", "File already attached: ") + file.name);
            A.focusComposerInput();
            return;
        }
        A.pendingFiles.push(file);
        A.renderFileChips();
        A.focusComposerInput();
    }

    function openDrivePicker() {
        if (!window.GBDrivePicker || typeof window.GBDrivePicker.open !== "function") {
            A.renderError(A.t("assistant.drive-error", "Could not load Drive."));
            return;
        }
        // Same scope/bucket the Drive view is looking at, and the shell's own
        // fetch, so the picker inherits the assistant's bearer token (#3290).
        var drive = window.GBDrive || {};
        window.GBDrivePicker.open({
            apiFetch: A.apiFetch,
            scope: drive.scope || "user",
            bucket: drive.bucket || "",
            maxBytes: A.pendingFileLimit,
            onFile: addPickedFile
        });
    }

    // The Drive button only makes sense when the build ships the drive feature.
    function syncDriveButton(button) {
        if (!button) { return; }
        var available = (A.compiledFeatures || []).indexOf("drive") !== -1;
        button.hidden = !available;
        button.setAttribute("aria-hidden", available ? "false" : "true");
        button.tabIndex = available ? 0 : -1;
    }

    // The composer binds this button when it composes its row, which can run
    // before this module is loaded (#3290): the click then lands on a listener
    // that is not openDrivePicker and nothing happens. Delegate once, in the
    // capture phase so it wins, and stay idempotent - a second handler must not
    // open a second overlay.
    function bindDriveDockOnce() {
        if (bindDriveDockOnce.bound) { return; }
        bindDriveDockOnce.bound = true;
        document.addEventListener("click", function (event) {
            var target = event.target;
            var button = target && target.closest ? target.closest("#gbDriveAttachDock") : null;
            if (!button) { return; }
            if (document.querySelector(".gb-drive-picker-overlay")) { return; }
            event.preventDefault();
            event.stopPropagation();
            openDrivePicker();
        }, true);
    }

    A.addPickedFile = addPickedFile;
    A.openDrivePicker = openDrivePicker;
    A.syncDriveButton = syncDriveButton;
    bindDriveDockOnce();
})();
