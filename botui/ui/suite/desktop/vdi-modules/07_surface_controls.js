(function () {
'use strict';
var VDI = window.VDI;
var toast = VDI.toast;

/* Fullscreen, keyboard, clipboard and contextual help for the VDI session
   surface. Kept apart from the session registry so each file stays small. */

function t(key, fallback, params) {
    return typeof window.gbT === "function"
        ? window.gbT(key, fallback, params || {})
        : fallback;
}

function inputMode() {
    return window.GBInputMode;
}

function sessionName(session) {
    return session.name || session.host + ":" + session.port;
}

function syncFullscreenButton(active) {
    var button = document.getElementById("btn-fullscreen");
    if (!button) return;
    if (typeof active !== "boolean") {
        active = inputMode() ? inputMode().isActive("vdi-input") : !!document.fullscreenElement;
    }
    var key = active ? "window-exit-fullscreen" : "player-fullscreen";
    var fallback = active ? "Exit fullscreen" : "Fullscreen";
    var label = t(key, fallback);
    button.setAttribute("data-i18n-title", key);
    button.setAttribute("data-i18n-aria-label", key);
    button.setAttribute("title", label);
    button.setAttribute("aria-label", label);
    button.setAttribute("aria-pressed", active ? "true" : "false");
}

function toggleFullscreen() {
    var session = VDI.currentSession;
    var IM = inputMode();
    var section = document.getElementById("vdi-canvas");
    var container = document.getElementById("vnc-container");
    var target = section || container;
    if (IM) {
        if (IM.isActive("vdi-input")) {
            IM.exit("vdi-input", { reason: "button" });
            return;
        }
        if (!session) {
            toast(t("vdi-needs-connection", "This needs an active connection"), "info");
            return;
        }
        if (!target || typeof target.requestFullscreen !== "function") {
            toast(t("vdi-fullscreen-unavailable", "Fullscreen is not available in this window"), "error");
            return;
        }
        IM.enter({
            name: "vdi-input",
            labelKey: "vdi-input-surface",
            labelFallback: "Remote desktop",
            destination: t("vdi-input-destination", "the remote desktop"),
            keyboard: true,
            escape: false,
            fullscreen: true,
            fullscreenElement: target,
            exitOnFullscreenLoss: true,
            exitLabelKey: "window-exit-fullscreen",
            exitFallback: "Exit fullscreen",
            onReleaseKeyboard: function () { doReleaseKeyboard(session, true); },
            onFullscreenChange: function (isFullscreen) {
                syncFullscreenButton(isFullscreen);
                if (!isFullscreen) doReleaseKeyboard(session, true);
            },
            onExit: function () { syncFullscreenButton(false); }
        });
        syncFullscreenButton(true);
        return;
    }
    if (document.fullscreenElement) {
        document.exitFullscreen().catch(function () { /* already left */ });
        syncFullscreenButton(false);
        return;
    }
    if (!target || typeof target.requestFullscreen !== "function") {
        toast(t("vdi-fullscreen-unavailable", "Fullscreen is not available in this window"), "error");
        return;
    }
    var attempt = target.requestFullscreen();
    if (attempt && typeof attempt.then === "function") {
        attempt.then(function () { syncFullscreenButton(true); }).catch(function () {
            toast(t("vdi-fullscreen-unavailable", "Fullscreen is not available in this window"), "error");
        });
    }
}

function clipboardSupported() {
    return !!(navigator.clipboard && typeof navigator.clipboard.readText === "function");
}

function toggleClipboard(session, button) {
    if (!clipboardSupported()) {
        toast(t("vdi-clipboard-unsupported", "Clipboard access is not available in this browser"), "error");
        return;
    }
    if (!session || !session.adapter || !session.connected) {
        toast(t("vdi-clipboard-needs-connection", "Clipboard requires an active connection"), "info");
        return;
    }
    var grant = navigator.permissions && navigator.permissions.query
        ? navigator.permissions.query({ name: "clipboard-read" }).catch(function () { return null; })
        : Promise.resolve(null);
    grant.then(function () {
        return navigator.clipboard.readText();
    }).then(function (text) {
        if (!text) {
            toast(t("vdi-clipboard-empty", "The clipboard is empty"), "info");
            return;
        }
        session.adapter.clipboardPaste(text);
        if (button) button.setAttribute("aria-pressed", "true");
        toast(t("vdi-clipboard-sent", "Clipboard sent"), "info");
    }).catch(function () {
        if (button) button.setAttribute("aria-pressed", "false");
        toast(t("vdi-clipboard-denied", "Clipboard permission was denied. Use the keyboard shortcut to paste inside the desktop."), "error");
    });
}

function doReleaseKeyboard(session, quiet) {
    var released = false;
    if (session && session.adapter && typeof session.adapter.releaseKeyboard === "function") {
        session.adapter.releaseKeyboard();
        released = true;
    }
    if (document.exitPointerLock) {
        try { document.exitPointerLock(); } catch (e) { /* not locked */ }
    }
    var IM = inputMode();
    var release = document.getElementById("btn-keyboard-release");
    if (release && typeof release.focus === "function" && !(IM && IM.isActive("vdi-input"))) {
        release.focus();
    }
    if (session) session.keyboardReleased = true;
    if (!quiet) {
        toast(released
            ? t("vdi-keyboard-released", "Keyboard released. Click the desktop to send input again.")
            : t("vdi-keyboard-nothing", "No keyboard capture to release"), "info");
    }
    return released;
}

function releaseKeyboard(session) {
    var IM = inputMode();
    if (IM && IM.isActive("vdi-input")) {
        IM.releaseKeyboard();
        return;
    }
    doReleaseKeyboard(session || VDI.currentSession, false);
}

function askAboutSession(session) {
    if (!window.GBEntityChat || !session || typeof window.GBEntityChat.mount !== "function") return;
    window.GBEntityChat.mount({
        id: "vdi-session",
        title: t("vdi-help-title", "Help with this desktop"),
        entity: {
            type: "app",
            id: "vdi",
            name: sessionName(session)
        },
        context: t("vdi-help-context", "Selected desktop session"),
        question: t("vdi-help-question", "How do I release the keyboard or reconnect to this desktop?"),
        recheck: function () {
            var sessions = VDI.sessions;
            return sessions && sessions.has(session.id)
                ? { allowed: true }
                : { allowed: false, message: t("vdi-help-denied", "You no longer have access to this session.") };
        }
    });
}

document.addEventListener("fullscreenchange", function () {
    var IM = inputMode();
    if (IM && IM.isActive("vdi-input")) return;
    syncFullscreenButton(!!document.fullscreenElement);
});

VDI.syncFullscreenButton = syncFullscreenButton;
VDI.toggleFullscreen = toggleFullscreen;
VDI.toggleClipboard = toggleClipboard;
VDI.releaseKeyboard = releaseKeyboard;
VDI.askAboutSession = askAboutSession;
})();
