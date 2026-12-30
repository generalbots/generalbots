document.addEventListener("DOMContentLoaded", async function () {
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

  const DEFAULT_SETTINGS = {
    serverUrl: "https://api.generalbots.com",
    gbServerUrl: "https://api.pragmatismo.com.br",
    enableProcessing: true,
    hideContacts: false,
    autoMode: false,
    grammarCorrection: true,
    authToken: "",
    instanceId: "",
    llmRouterServerUrl: "",
    storeOriginals: false,
    authenticated: false,
    officeAssistantEnabled: true,
    officeTargetLanguage: "English",
    stats: {
      messagesProcessed: 0,
      correctionsMade: 0,
      autoReplies: 0,
    },
  };

  await loadSettings();
  await checkAuthStatus();
  loadStats();

  setupEventListeners();

  async function loadSettings() {
    return new Promise((resolve) => {
      chrome.storage.sync.get(DEFAULT_SETTINGS, function (items) {
        document.getElementById("server-url").value =
          items.llmRouterServerUrl ||
          items.serverUrl ||
          DEFAULT_SETTINGS.serverUrl;
        document.getElementById("grammar-correction").checked =
          items.grammarCorrection;
        document.getElementById("enable-processing").checked =
          items.enableProcessing;
        document.getElementById("hide-contacts").checked = items.hideContacts;
        document.getElementById("auto-mode").checked = items.autoMode;
        document.getElementById("office-assistant-enabled").checked =
          items.officeAssistantEnabled;

        resolve(items);
      });
    });
  }

  async function checkAuthStatus() {
    return new Promise((resolve) => {
      chrome.runtime.sendMessage({ action: "llmRouterStatus" }, (router) => {
        const statusBar = document.getElementById("status-bar");
        const authSection = document.getElementById("auth-section");
        const statusDot = statusBar.querySelector(".status-dot");
        const statusText = statusBar.querySelector(".status-text");

        if (router && router.connected) {
          statusBar.classList.add("connected");
          statusBar.classList.remove("disconnected");
          statusDot.style.background = "#22c55e";
          statusText.textContent =
            "Connected" + (router.pairedEmail ? ` (${router.pairedEmail})` : "");
          authSection.style.display = "none";
        } else {
          statusBar.classList.add("disconnected");
          statusBar.classList.remove("connected");
          statusDot.style.background = "#ef4444";
          statusText.textContent = "Not connected";
          authSection.style.display = "block";
        }

        resolve(router);
      });
    });
  }

  function loadStats() {
    chrome.storage.local.get(["stats"], function (result) {
      const stats = result.stats || DEFAULT_SETTINGS.stats;
      document.getElementById("messages-processed").textContent =
        stats.messagesProcessed || 0;
      document.getElementById("corrections-made").textContent =
        stats.correctionsMade || 0;
      document.getElementById("auto-replies").textContent =
        stats.autoReplies || 0;
    });
  }

  function setupEventListeners() {
    document
      .getElementById("save-settings")
      .addEventListener("click", saveSettings);

    document
      .getElementById("pair-btn")
      .addEventListener("click", handlePairingCode);

    document.getElementById("open-options").addEventListener("click", () => {
      chrome.runtime.openOptionsPage();
    });

    const toggles = [
      "grammar-correction",
      "enable-processing",
      "hide-contacts",
      "auto-mode",
      "office-assistant-enabled",
    ];
    toggles.forEach((id) => {
      document.getElementById(id).addEventListener("change", function () {
        saveSettings(true);
      });
    });
  }

  async function saveSettings(silent = false) {
    const settings = {
      serverUrl: document.getElementById("server-url").value.trim(),
      grammarCorrection: document.getElementById("grammar-correction").checked,
      enableProcessing: document.getElementById("enable-processing").checked,
      hideContacts: document.getElementById("hide-contacts").checked,
      autoMode: document.getElementById("auto-mode").checked,
      officeAssistantEnabled: document.getElementById("office-assistant-enabled").checked,
    };

    return new Promise((resolve) => {
      chrome.storage.sync.set(settings, function () {
        chrome.tabs.query(
          { url: "https://web.whatsapp.com/*" },
          function (tabs) {
            tabs.forEach((tab) => {
              chrome.tabs.sendMessage(tab.id, {
                action: "settingsUpdated",
                settings: settings,
              });
            });
          },
        );

        if (!silent) {
          showFeedback("save-settings", "Saved!", "success");
        }

        resolve(settings);
      });
    });
  }

  async function handlePairingCode() {
    const codeInput = document.getElementById("pairing-code");
    const pairBtn = document.getElementById("pair-btn");
    const code = codeInput.value.trim();
    if (!code) {
      showNotification(
        "Enter the pairing code from General Bots Settings → AI accounts.",
        "error",
      );
      return;
    }

    const serverUrl = document.getElementById("server-url").value.trim();
    await saveSettings(true);
    pairBtn.disabled = true;
    pairBtn.innerHTML = '<span class="btn-icon">⏳</span> Pairing...';

    chrome.runtime.sendMessage(
      { action: "llmRouterPair", code, serverUrl },
      (response) => {
        pairBtn.disabled = false;
        pairBtn.innerHTML = '<span class="btn-icon">🔗</span> Pair by code';

        if (response && response.success) {
          codeInput.value = "";
          showNotification(
            `Paired${response.email ? " as " + response.email : ""}!`,
            "success",
          );
          setTimeout(checkAuthStatus, 1200);
        } else {
          showNotification(
            (response && response.error) || "Pairing failed",
            "error",
          );
        }
      },
    );
  }

  function showFeedback(buttonId, message, type = "success") {
    const button = document.getElementById(buttonId);
    const originalHTML = button.innerHTML;
    const originalDisabled = button.disabled;

    button.disabled = true;
    button.innerHTML = `<span class="btn-icon">${type === "success" ? "✓" : "✗"}</span> ${message}`;
    button.classList.add(`btn-${type}`);

    setTimeout(() => {
      button.innerHTML = originalHTML;
      button.disabled = originalDisabled;
      button.classList.remove(`btn-${type}`);
    }, 1500);
  }

  function showNotification(message, type = "info") {
    const existing = document.querySelector(".popup-notification");
    if (existing) existing.remove();

    const notification = document.createElement("div");
    notification.className = `popup-notification ${type}`;
    notification.setAttribute("role", "status");
    notification.setAttribute("aria-live", "polite");
    notification.textContent = message;

    document.body.appendChild(notification);

    setTimeout(() => {
      notification.classList.add("fade-out");
      setTimeout(() => notification.remove(), 300);
    }, 3000);
  }
});
