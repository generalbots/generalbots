function localizeOfficeUi() {
    const i18n = window.GBOfficeI18n;
    if (!i18n || typeof document.querySelectorAll !== "function") return;
    const locale = i18n.resolveLocale(
        (typeof navigator !== "undefined" && navigator.language) || "en",
    );
    const nodes = document.querySelectorAll("[data-office-i18n]");
    for (let i = 0; i < nodes.length; i += 1) {
        const key = nodes[i].getAttribute("data-office-i18n");
        if (key) nodes[i].textContent = i18n.t(locale, key);
    }
}

function localizeStaticUi() {
    if (typeof chrome === "undefined" || !chrome.i18n ||
        typeof chrome.i18n.getMessage !== "function") return;
    const nodes = document.querySelectorAll("[data-i18n]");
    for (let i = 0; i < nodes.length; i += 1) {
        const key = nodes[i].getAttribute("data-i18n");
        if (!key) continue;
        const text = chrome.i18n.getMessage(key);
        if (text) nodes[i].textContent = text;
    }
}

localizeOfficeUi();
localizeStaticUi();

document.querySelectorAll(".tab").forEach((tab) => {
    tab.addEventListener("click", function () {
        document
            .querySelectorAll(".tab")
            .forEach((t) => t.classList.remove("active"));
        document
            .querySelectorAll(".tab-content")
            .forEach((c) => c.classList.remove("active"));

        this.classList.add("active");
        document
            .getElementById(this.dataset.tab)
            .classList.add("active");
    });
});

async function loadSettings() {
    const defaults = {
        serverUrl: "https://api.generalbots.com",
        gbServerUrl: "https://api.pragmatismo.com.br",
        instanceId: "",
        apiTimeout: 10000,
        grammarCorrection: true,
        showPreview: true,
        correctionLanguage: "auto",
        autoMode: false,
        autoApproval: true,
        responseStyle: "professional",
        customInstructions: "",
        hideContacts: false,
        hideIndicators: false,
        localOnly: false,
        storeOriginals: false,
        debugMode: false,
        showPanel: true,
        shortcut: "Ctrl+Shift+G",
        officeAssistantEnabled: true,
        officeDocsEnabled: true,
        officeSheetsEnabled: true,
        officeSlidesEnabled: true,
        officeTargetLanguage: "English",
    };

    chrome.storage.sync.get(defaults, (items) => {
        document.getElementById("server-url").value =
            items.serverUrl;
        document.getElementById("gb-server-url").value =
            items.gbServerUrl;
        document.getElementById("instance-id").value =
            items.instanceId;
        document.getElementById("api-timeout").value =
            items.apiTimeout;
        document.getElementById("grammar-correction").checked =
            items.grammarCorrection;
        document.getElementById("show-preview").checked =
            items.showPreview;
        document.getElementById("correction-language").value =
            items.correctionLanguage;
        document.getElementById("auto-mode").checked =
            items.autoMode;
        document.getElementById("auto-approval").checked =
            items.autoApproval;
        document.getElementById("response-style").value =
            items.responseStyle;
        document.getElementById("custom-instructions").value =
            items.customInstructions;
        document.getElementById("hide-contacts").checked =
            items.hideContacts;
        document.getElementById("hide-indicators").checked =
            items.hideIndicators;
        document.getElementById("local-only").checked =
            items.localOnly;
        document.getElementById("store-originals").checked =
            items.storeOriginals;
        document.getElementById("debug-mode").checked =
            items.debugMode;
        document.getElementById("show-panel").checked =
            items.showPanel;
        document.getElementById("shortcut").value = items.shortcut;
        document.getElementById("office-assistant-enabled").checked =
            items.officeAssistantEnabled;
        document.getElementById("office-docs-enabled").checked =
            items.officeDocsEnabled;
        document.getElementById("office-sheets-enabled").checked =
            items.officeSheetsEnabled;
        document.getElementById("office-slides-enabled").checked =
            items.officeSlidesEnabled;
        document.getElementById("office-target-language").value =
            items.officeTargetLanguage;
    });

    chrome.runtime.sendMessage(
        { action: "getAuthStatus" },
        (response) => {
            const statusEl =
                document.getElementById("auth-status");
            const badgeEl = document.getElementById("auth-badge");

            if (response && response.authenticated) {
                statusEl.textContent = `Connected as ${response.whatsappNumber || "User"}`;
                badgeEl.textContent = "Connected";
                badgeEl.className = "badge badge-success";
            } else {
                statusEl.textContent = "Not connected";
                badgeEl.textContent = "Disconnected";
                badgeEl.className = "badge badge-error";
            }
        },
    );
}
