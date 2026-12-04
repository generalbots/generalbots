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

    projectId: function () {
        if (typeof window.currentProjectId !== "undefined" && window.currentProjectId) {
            return window.currentProjectId;
        }
        try {
            return sessionStorage.getItem("gb-vibe-project-id") || null;
        } catch (e) {
            return null;
        }
    },

    projectName: function () {
        if (typeof window.currentProject !== "undefined" && window.currentProject) {
            return String(window.currentProject);
        }
        try {
            var n = sessionStorage.getItem("gb-vibe-project-name");
            if (n) return n;
        } catch (e) {
        }
        return "vibe";
    },
};
