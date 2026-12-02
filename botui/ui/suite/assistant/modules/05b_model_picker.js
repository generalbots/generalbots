"use strict";
/**
 * 05b_model_picker.js - Model picker button and dropdown menu.
 *
 * Extracted from 05_composer.js for file-size compliance (< 450 lines).
 */

(function () {
    var A = window.GBAssistant;
    /* The CLI's own default model reads "Padrão do agente"; other labels are model names. */
    A.agentModelLabel = function (m) {
        if (m && m.id === "default") { return (A.locale || "").startsWith("pt") ? "Padrão do agente" : "Agent default"; }
        return m ? (m.label || m.id) : "";
    };

    function esc(s) { return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"); }

    /* ---- Model name helpers ---- */
    A.shortModelName = function (model) {
        if (!model) { return ""; }
        /* A linked subscription agent is "sub:<provider>" (its own default,
           shown by the agent's name) or "sub:<provider>/<model>" (the model's label). */
        if (/^sub:/.test(String(model))) {
            var rest = String(model).slice(4), cut = rest.indexOf("/");
            var id = cut >= 0 ? rest.slice(0, cut) : rest, modelId = cut >= 0 ? rest.slice(cut + 1) : "";
            if (modelId && modelId !== "default") { return A.subscriptionLabel(model); }
            var hit = (A.linkedAgents || []).filter(function (x) { return x.id === id; })[0];
            var meta = !hit && A._agentMeta ? A._agentMeta(id) : null;
            return hit ? hit.name : meta ? meta.name : id;
        }
        /* An account model is "acct:<provider>/<model>": show just the model. */
        var s = String(model).replace(/^acct:[^/]+\//, "");
        var slash = s.lastIndexOf("/");
        if (slash >= 0) { s = s.substring(slash + 1); }
        var bslash = s.lastIndexOf("\\");
        if (bslash >= 0) { s = s.substring(bslash + 1); }
        if (s.toLowerCase().endsWith(".gguf")) { s = s.substring(0, s.length - 5); }
        s = s.replace(/[-_](Q\d[_.]\w{1,4})$/i, "");
        var colon = s.indexOf(":");
        if (colon > 0) { s = s.substring(0, colon); }
        return s;
    };

    /* "sub:<provider>/<model>" names the agent's model; "sub:<provider>" its own default. */
    A.subscriptionLabel = function (value) {
        var rest = String(value).slice(4), cut = rest.indexOf("/");
        var provider = cut >= 0 ? rest.slice(0, cut) : rest, modelId = cut >= 0 ? rest.slice(cut + 1) : "";
        var sub = (A.subscriptions || []).filter(function (x) { return x.provider === provider; })[0];
        if (modelId) {
            var m = sub && (sub.models || []).filter(function (x) { return x.id === modelId; })[0];
            return m ? (A.agentModelLabel(m)) : modelId;
        }
        if (sub) { return sub.label || provider; }
        var hit = (A.linkedAgents || []).filter(function (x) { return x.id === provider; })[0];
        return hit ? hit.name : provider;
    };

    A.fullModelName = function (model) {
        if (!model) { return ""; }
        if (/^sub:/.test(String(model))) { return A.shortModelName(model); }
        var s = String(model).replace(/^acct:[^/]+\//, "");
        var slash = s.lastIndexOf("/");
        if (slash >= 0) { s = s.substring(slash + 1); }
        var bslash = s.lastIndexOf("\\");
        if (bslash >= 0) { s = s.substring(bslash + 1); }
        return s;
    };

    var shortModelName = A.shortModelName;

    /* ---- Render / update ---- */
    A.renderModelPickers = function () {
        closeModelMenu();
        if (A.loadLinkedAgents && !A._agentsAsked) {
            A._agentsAsked = true;
            A.loadLinkedAgents().then(function () { A.renderModelPickers(); });
        }
        var pickers = document.querySelectorAll(".gb-model-picker");
        for (var p = 0; p < pickers.length; p++) { replaceWithButton(pickers[p]); }
        var btns = document.querySelectorAll(".gb-model-btn");
        for (var b = 0; b < btns.length; b++) { updateBtnLabel(btns[b]); }
        if (A.syncEngineUsage) { A.syncEngineUsage(); }
    };

    function updateBtnLabel(btn) {
        var label = btn.querySelector(".gb-model-btn-label");
        if (label) {
            var raw = A.selectedModel || A.defaultModel || "";
            label.textContent = shortModelName(raw) || tr("Selecionar motor", "Select an engine");
            btn.title = A.fullModelName(raw);
        }
        var mark = btn.querySelector(".gb-model-btn-logo");
        if (mark && A.engineLogo) { mark.innerHTML = A.engineLogo(A.selectedModel || A.defaultModel || ""); }
    }

    function replaceWithButton(select) {
        if (select.dataset.replaced) { return; }
        select.dataset.replaced = "1";
        var btn = document.createElement("button");
        btn.className = "gb-model-btn";
        btn.type = "button";
        var short = shortModelName(A.selectedModel || A.defaultModel || "");
        btn.setAttribute("aria-expanded", "false");
        btn.innerHTML = '<span class="gb-model-btn-logo"></span><span class="gb-model-btn-label">' + esc(short || A.t("settings.model", "Model")) + '</span>' +
            '<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="6 9 12 15 18 9"/></svg>';
        btn.addEventListener("click", function (e) { e.stopPropagation(); toggleModelMenu(btn); });
        select.style.display = "none";
        select.parentNode.insertBefore(btn, select.nextSibling);
    }

    /* ---- Dropdown ---- */
    var activeModelMenu = null;

    function toggleModelMenu(anchor) {
        if (activeModelMenu) {
            var wasActive = activeModelMenu.previousElementSibling === anchor;
            closeModelMenu();
            if (wasActive) { return; }
        }
        var menu = document.createElement("div");
        menu.className = "gb-model-menu";
        anchor.setAttribute("aria-expanded", "true");
        activeModelMenu = menu;
        A.buildEngineMenu(menu, {
            pick: selectModel,
            switchTo: switchTo,
            close: closeModelMenu,
            isOpen: function () { return activeModelMenu === menu; }
        });
        var wrap = anchor.parentElement;
        wrap.classList.add("gb-model-anchor");
        anchor.after(menu);
        A.fitEngineMenu(menu);
        /* Keyboard-navigation hook (05f_model_menu_keys.js). Must fire
           after the menu is in the DOM so focus() works. */
        if (typeof A.onModelMenuOpen === "function") { A.onModelMenuOpen(menu, anchor); }
        document.addEventListener("click", closeModelMenuOutside);
        document.addEventListener("keydown", closeModelMenuOnEscape);
    }

    function tr(ptT, enT) { return A.locale && A.locale.startsWith("pt") ? ptT : enT; }

    function setPickersBusy(on) {
        var btns = document.querySelectorAll(".gb-model-btn");
        for (var i = 0; i < btns.length; i++) {
            btns[i].disabled = on;
            var label = btns[i].querySelector(".gb-model-btn-label");
            if (label && on) { label.textContent = tr("Trocando o modelo…", "Switching the model…"); }
        }
    }

    function switchTo(target) {
        closeModelMenu();
        var shared = A._modelShared || {};
        function run() {
            setPickersBusy(true);
            var req = target.local
                ? A.apiFetch("/api/llm/local/activate", { method: "POST", body: JSON.stringify({ model_id: target.local }) })
                : A.apiFetch("/api/llm/config", { method: "PUT", body: JSON.stringify({ mode: target.mode }) });
            req.then(function (r) {
                return r.json().catch(function () { return { error: "http_" + r.status }; })
                    .then(function (d) { return r.ok && !d.error ? "" : (d.error || "http_" + r.status); });
            }).catch(function () { return "unreachable"; }).then(function (failure) {
                return A.loadModels().then(function () {
                    setPickersBusy(false);
                    A.renderModelPickers();
                    if (typeof A.renderStatus === "function") { A.renderStatus(); }
                    if (failure && shared.showFailure) { shared.showFailure(failure); }
                });
            });
        }
        if (target.mode === "free" && A.confirmExternal) {
            A.confirmExternal({ name: tr("Modelo gratuito", "Free model"), host: shared.t ? shared.t("freeHost") : "", mode: "free" },
                visible(".gb-motor"), run);
        } else {
            run();
        }
    }

    /* The empty state and the conversation each have a composer; one shows. */
    function visible(selector) {
        return Array.from(document.querySelectorAll(selector)).filter(function (x) { return x.offsetParent; })[0] || null;
    }

    function closeModelMenu() {
        if (!activeModelMenu) { return; }
        var menu = activeModelMenu;
        var anchor = menu.previousElementSibling;
        activeModelMenu = null;
        document.removeEventListener("click", closeModelMenuOutside);
        document.removeEventListener("keydown", closeModelMenuOnEscape);
        if (anchor) { anchor.setAttribute("aria-expanded", "false"); }
        if (menu.parentNode) { menu.remove(); }
    }

    function closeModelMenuOutside(event) {
        if (activeModelMenu && !activeModelMenu.contains(event.target)) { closeModelMenu(); }
    }

    function closeModelMenuOnEscape(event) {
        if (event.key !== "Escape" || !activeModelMenu) { return; }
        var anchor = activeModelMenu.previousElementSibling;
        event.stopPropagation();
        closeModelMenu();
        if (anchor) { anchor.focus(); }
    }

    function selectModel(model) {
        var anchor = activeModelMenu ? activeModelMenu.previousElementSibling : null;
        closeModelMenu();
        A.pickEngine(model, anchor || visible(".gb-model-btn"));
    }

    /* Picks an engine for the chat from any surface (this menu, Settings >
       Modelo): the first send outside this computer asks next to `anchor`. */
    A.pickEngine = function (model, anchor, onApplied) {
        function apply() { applyModel(model); if (onApplied) { onApplied(); } }
        if (!A.externalTarget || !A.confirmExternal) { apply(); return; }
        A.externalTarget(model).then(function (target) { A.confirmExternal(target, anchor, apply); });
    };

    /* Exposed for the keyboard-navigation module (05f). */
    A.closeModelMenu = closeModelMenu;

    function applyModel(model) {
        A.selectedModel = model;
        try { localStorage.setItem("gb-model-preference", model); } catch (e) { /* */ }
        if (typeof A.syncAgentToggle === "function") { A.syncAgentToggle(); }
        A.renderModelPickers();
        A.renderStatus();
        closeModelMenu();
    }
})();
