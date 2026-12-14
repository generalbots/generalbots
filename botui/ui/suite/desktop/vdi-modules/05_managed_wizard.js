(function () {
'use strict';
// #3434 — the "New desktop" wizard. Split from 04_managed.js so the managed
// list/lifecycle and the provisioning wizard stay inside the file-size limit.
var HOST = window.VDI.Managed;
var STATE = HOST.state;
var STAGE_KEYS = HOST.stageKeys;

function t(key, fallback, params) { return HOST.t(key, fallback, params); }
function esc(value) { return HOST.esc(value); }
function toast(message, type) { return HOST.toast(message, type); }
function loadProfiles() { return HOST.profiles(); }
function mergeItem(item) { return HOST.merge(item); }
function pollUntilSettled(id, attempt) { return HOST.poll(id, attempt); }

function renderWizardProfiles() {
    var host = document.getElementById("desktop-profile-grid");
    if (!host) return;
    if (!STATE.profiles.length) {
        host.innerHTML = '<p class="vdi-wizard-note">' + esc(t("vdi-profile-loading", "Loading profiles…")) + '</p>';
        return;
    }
    host.innerHTML = STATE.profiles.map(function (profile, index) {
        var label = t(profile.label_key, profile.id);
        var limits = profile.id === "custom"
            ? t("vdi-profile-custom-hint", "Choose your own CPU, RAM and disk")
            : t("vdi-profile-limits", "{cpu} vCPU · {mem} GB · {disk} GB", {
                cpu: profile.cpu, mem: Math.round(profile.memory_mb / 1024), disk: profile.disk_gb
            });
        return '<label class="vdi-profile-option">' +
            '<input type="radio" name="desktop-profile" value="' + esc(profile.id) + '"' + (index === 0 ? " checked" : "") + '>' +
            '<span class="vdi-profile-body"><strong>' + esc(label) + '</strong><small>' + esc(limits) + '</small></span>' +
            '</label>';
    }).join("");
    host.querySelectorAll('input[name="desktop-profile"]').forEach(function (input) {
        input.addEventListener("change", function () {
            var custom = document.getElementById("desktop-custom");
            if (custom) custom.classList.toggle("hidden", input.value !== "custom");
        });
    });
}

async function openWizard() {
    var overlay = document.getElementById("desktop-wizard-overlay");
    if (!overlay) return;
    if (STATE.incusAvailable === false) {
        toast(t("vdi-incus-unavailable", "Incus is not available on this host."), "error");
        return;
    }
    if (STATE.quota && STATE.items.length >= STATE.quota) {
        toast(t("vdi-quota-reached", "Desktop quota reached ({used}/{total})", { used: STATE.items.length, total: STATE.quota }), "error");
        return;
    }
    overlay.classList.remove("hidden");
    var name = document.getElementById("desktop-name");
    if (name) name.focus();
    if (!STATE.profiles.length) await loadProfiles();
    renderWizardProfiles();
    var note = document.getElementById("desktop-wizard-note");
    if (note) {
        note.textContent = t("vdi-wizard-note", "The desktop is created on this host with Incus and connected automatically when ready.");
    }
    var progress = document.getElementById("desktop-progress");
    if (progress) progress.classList.add("hidden");
}

function closeWizard() {
    var overlay = document.getElementById("desktop-wizard-overlay");
    if (overlay) overlay.classList.add("hidden");
}

function wizardPayload() {
    var nameField = document.getElementById("desktop-name");
    var selected = document.querySelector('input[name="desktop-profile"]:checked');
    var payload = {
        name: nameField ? nameField.value.trim() : "",
        profile: selected ? selected.value : "standard"
    };
    if (payload.profile === "custom") {
        payload.cpu = parseInt((document.getElementById("desktop-cpu") || {}).value, 10) || 2;
        payload.memory_mb = parseInt((document.getElementById("desktop-memory") || {}).value, 10) || 4096;
        payload.disk_gb = parseInt((document.getElementById("desktop-disk") || {}).value, 10) || 20;
    }
    return payload;
}

function renderProgress(stage) {
    var progress = document.getElementById("desktop-progress");
    var steps = document.getElementById("desktop-progress-steps");
    if (!progress || !steps) return;
    progress.classList.remove("hidden");
    var stages = ["launching", "starting", "network", "vnc", "ready"];
    steps.innerHTML = stages.map(function (key) {
        var done = stages.indexOf(stage) >= stages.indexOf(key);
        return '<li class="' + (done ? "done" : "") + '">' + esc(t(STAGE_KEYS[key], key)) + '</li>';
    }).join("");
}

async function submitWizard() {
    var payload = wizardPayload();
    if (!payload.name || payload.name.length < 2) {
        toast(t("vdi-name-required", "Give the desktop a name"), "error");
        return;
    }
    var button = document.getElementById("btn-wizard-create");
    if (button) button.disabled = true;
    try {
        var response = await fetch("/api/desktop/managed", {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload)
        });
        var body = await response.json().catch(function () { return {}; });
        if (!response.ok || body.success === false) {
            throw new Error((body && body.error) || ("HTTP " + response.status));
        }
        var item = body.data;
        mergeItem(item);
        closeWizard();
        toast(t("vdi-desktop-created", "Desktop created — provisioning started"), "success");
        renderProgress(item.stage || "launching");
        pollUntilSettled(item.id, 0);
    } catch (error) {
        toast(t("vdi-create-failed", "Could not create the desktop: {error}", { error: error.message }), "error");
    } finally {
        if (button) button.disabled = false;
    }
}


window.VDI.ManagedWizard = {
    open: openWizard,
    close: closeWizard,
    submit: submitWizard
};

function bindWizard() {
    var close = document.getElementById("btn-wizard-close");
    if (close) close.addEventListener("click", closeWizard);
    var cancel = document.getElementById("btn-wizard-cancel");
    if (cancel) cancel.addEventListener("click", closeWizard);
    var create = document.getElementById("btn-wizard-create");
    if (create) create.addEventListener("click", submitWizard);
}

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bindWizard);
} else {
    bindWizard();
}
})();
