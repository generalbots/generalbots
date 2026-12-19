"use strict";
"use strict";

window.VibeShell = window.VibeShell || {
    PALETTE_POS_PREFIX: "gb.vibe.shell.palette.",
    mode: "toolbar",

    normalize: function () {
        return "toolbar";
    },

    setMode: function () {
        this.mode = "toolbar";
        document.body.classList.add("vibe-toolbar-mode");
        return this.mode;
    },

    isToolbar: function () {
        return true;
    },

    detectToolbar: function () {
        this.setMode("toolbar");
        return Promise.resolve(true);
    },

    /* #4506 — only a hydrated selection is a valid current project. The stored
       id is a request to restore, resolved against the project list before
       globals, selectors or Source Control use it. */
    projectId: function () {
        var raw = typeof window.currentProjectId !== "undefined"
            ? window.currentProjectId
            : (typeof currentProjectId !== "undefined" ? currentProjectId : null);
        return raw ? String(raw) : null;
    },

    projectName: function () {
        var raw = typeof window.currentProject !== "undefined" ? window.currentProject : "";
        return raw ? String(raw) : "";
    },

    storedProjectId: function () {
        try {
            return sessionStorage.getItem("gb-vibe-project-id") ||
                localStorage.getItem("gb-vibe-project-id") || null;
        } catch (e) {
            return null;
        }
    },

    storedProjectName: function () {
        try {
            return sessionStorage.getItem("gb-vibe-project-name") ||
                localStorage.getItem("gb-vibe-project-name") || "";
        } catch (e) {
            return "";
        }
    },
};
